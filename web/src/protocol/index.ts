// Generated from the Rust types in crates/bigjson/src/protocol/.
// Do not edit. To write this file again: cargo protocol-types

/**
 * `analyze`: reads filter text for the editor. All positions count UTF-16
 * units from 0, as JavaScript does. Phase 2.
 */
export type Analyze = { file: FileId, container: ContainerPath, 
/**
 * Other files, whose fields are offered together with those of `file`. As in `profile.get`.
 */
more?: Array<FileId>, text: string, cursor: number, 
/**
 * The answer has the tree of the filter. Absent means no.
 */
tree?: boolean, };

/**
 * The answer to `analyze`.
 */
export type AnalyzeAnswer = { 
/**
 * In order, without the white space between them.
 */
tokens: Array<Token>, 
/**
 * `null` when the text is a condition, or empty.
 */
error: FilterError | null, 
/**
 * What may be inserted at the cursor, best first.
 */
completions: Array<Completion>, 
/**
 * The filter as levels and rows. Only when it was asked for. Absent when the text is empty,
 * has an error, or has more than 500 nodes.
 */
tree?: FilterNode, };

/**
 * Where a view is after a save: record ids change with it.
 */
export type Anchor = { view: ViewId, 
/**
 * The view's container with its new id, or `null` if it no longer exists.
 */
container: ContainerPath | null, 
/**
 * The new id of the record in the view's last `view.hint`, or of a
 * neighbour if it was deleted. `null` if there is no record.
 */
anchor: RecordId | null, 
/**
 * From the old ids in `keep` to the new ones. Deleted records are left out.
 */
ids: Partial<Record<RecordId, RecordId>>, };

/**
 * An answer as it travels: `{"re": 7, …}`. `T` is the answer type of the
 * request with that id. A failed request gets the event `error` instead.
 */
export type AnswerMessage<T> = { 
/**
 * The `id` of the request.
 */
re: number, } & T;

/**
 * From the name of a request to the type of its answer. Only for
 * TypeScript: no value of this type is ever made.
 */
export type Answers = { hello: HelloAnswer, "prefs.get": Prefs, "prefs.set": Empty, "fs.list": FsListAnswer, "fs.complete": FsCompleteAnswer, "fs.recent": FsRecentAnswer, "fs.locate": FsLocateAnswer, "file.open": FileAnswer, "file.close": Empty, "file.reload": FileAnswer, "file.show": Empty, "view.open": ViewOpenAnswer, "view.window": ViewWindowAnswer, "view.hint": Empty, "view.close": Empty, "tally.open": TallyOpenAnswer, "tally.close": Empty, "record.get": RecordGetAnswer, "profile.get": ProfileGetAnswer, analyze: AnalyzeAnswer, export: ExportAnswer, "query.analyze": QueryAnalyzeAnswer, "export.preview": ExportPreviewAnswer, cancel: Empty, "session.list": SessionListAnswer, "session.open": SessionOpenAnswer, "session.create": SessionOpenAnswer, "session.rename": Empty, "session.duplicate": SessionDuplicateAnswer, "session.delete": Empty, "session.save": Empty, "session.mend": Empty, "index.list": ContainerIndexes, "index.create": Empty, "index.rebuild": Empty, "index.stop": Empty, "index.delete": Empty, "stages.get": StagesAnswer, "stages.change": StagesAnswer, "stages.text": StagesTextAnswer, "storage.get": StorageGetAnswer, "storage.clear": StorageClearAnswer, "change.add": ChangeAddAnswer, "change.undo": Empty, "change.redo": Empty, "change.discard": Empty, "change.revert": Empty, "change.list": ChangeListAnswer, "changes.export": ChangesExportAnswer, "bulk.preview": BulkPreviewAnswer, "container.find": ContainerFindAnswer, "container.named": ContainerFindAnswer, save: SaveAnswer, "save.as": FileAnswer, "schema.infer": SchemaInferAnswer, };

/**
 * What a bulk change does to each record. `path` is path text as in
 * Conditions, such as `items[].price`. In `set`, `text` is the new value as
 * JSON text. In `rename`, `to` is the new name, unescaped. `delete` marks the
 * records deleted.
 */
export type BulkAction = { "op": "set", path: string, text: string, } | { "op": "remove", path: string, } | { "op": "rename", path: string, to: string, } | { "op": "delete", };

/**
 * `bulk.preview`: what a bulk change would do. Phase 3.
 */
export type BulkPreview = { view: ViewId, action: BulkAction, };

/**
 * The answer to `bulk.preview`.
 */
export type BulkPreviewAnswer = { 
/**
 * The number of records that the change would apply to, as far as counted.
 */
count: number, 
/**
 * The count is complete, so the change can be added.
 */
complete: boolean, 
/**
 * How many of them stay as they are because each is above 64 MiB as it looks now. One
 * that only the change itself would make so large stays as it is, too, and is not among
 * these. Not there while the count is not complete, and for `delete`, which has no such
 * limit.
 */
tooLarge?: number, 
/**
 * The first records that the change would apply to.
 */
samples: Array<BulkSample>, };

/**
 * A record in the answer to `bulk.preview`.
 *
 * `before` and `after` are the JSON text of the value at the action's path (for
 * a path with `[]`: of the outermost array), or of the whole record for
 * `delete`. A long text is cut and then ends with `…`. `null` means that there
 * is no such value: the field is missing, or it is gone after the change.
 */
export type BulkSample = { id: RecordId, 
/**
 * `null` when it is not known yet, and for an inserted record.
 */
number: number | null, before: string | null, after: string | null, };

/**
 * Which records a bulk change was made for: the view's spec, without the text
 * of a schema.
 */
export type BulkWhere = { "mode": "filter", text: string, 
/**
 * The stages above `text`, as in the view.
 */
within?: Array<StageFilter>, } | { "mode": "schema", show: SchemaShow, kind?: string, 
/**
 * As for a filter.
 */
within?: Array<StageFilter>, };

/**
 * `cancel`: stops another request. The stopped request ends with the error
 * `cancelled`; a stopped count ends with `cancelled` in `view.count`. For a
 * `record.get` it stops the reading of a very large record. Phase 1.
 */
export type Cancel = { 
/**
 * The `id` of a `view.window`, `view.open`, `record.get`, `save`, `save.as`,
 * `export` or `export.preview`.
 */
target: number, };

/**
 * A change to one record, or a bulk change. Every `text` is JSON text, and
 * `to` is a name, unescaped.
 *
 * - `set`: replaces the value that `path` leads to.
 * - `rename`: renames the key that `path` leads to. An empty `path` renames
 *   only the member that `id` names, in an object container; an `nth` beside it
 *   must be its own number. With a `path`, `nth` says which of the members with
 *   the last name is meant, from 1 in the order of the text; without it all of
 *   them are renamed.
 * - `replace`: replaces the whole record.
 * - `insert`: inserts a new record after the record `after`; `null` is the start.
 * - `duplicate`: inserts a copy of a record after it.
 * - `delete`: marks a record deleted.
 * - `bulk`: applies an action to the records that the view's spec matches.
 */
export type Change = { "kind": "set", container: ContainerPath, id: RecordId, path: ValuePath, text: string, } | { "kind": "rename", container: ContainerPath, id: RecordId, path: ValuePath, to: string, nth?: number, } | { "kind": "replace", container: ContainerPath, id: RecordId, text: string, } | { "kind": "insert", container: ContainerPath, after: RecordId | null, text: string, } | { "kind": "duplicate", container: ContainerPath, id: RecordId, } | { "kind": "delete", container: ContainerPath, id: RecordId, } | { "kind": "bulk", view: ViewId, action: BulkAction, };

/**
 * `change.add`: adds a pending change. Phase 3.
 */
export type ChangeAdd = { file: FileId, change: Change, 
/**
 * The `rev` of the answer in which the page saw the record. When the file was read again or
 * saved since, the answer is `not_open`: the same id can be another record by now.
 */
rev?: number, };

/**
 * The answer to `change.add`.
 */
export type ChangeAddAnswer = { 
/**
 * The number of the change in its file.
 */
seq: number, 
/**
 * The id of the new record, after `insert` and `duplicate`.
 */
id?: RecordId, };

/**
 * `change.discard`: drops all pending changes. Can be undone. Phase 3.
 */
export type ChangeDiscard = { file: FileId, };

/**
 * A pending change in the answer to `change.list`.
 */
export type ChangeEntry = { seq: number, 
/**
 * The value or the record that it belongs to is gone, so Save leaves it out.
 */
rests?: boolean, } & ({ "kind": "set", container: ContainerPath, id: RecordId, number: number | null, path: ValuePath, before: string, after: string, } | { "kind": "rename", container: ContainerPath, id: RecordId, number: number | null, path: ValuePath, before: string, after: string, } | { "kind": "replace", container: ContainerPath, id: RecordId, number: number | null, before: string, after: string, } | { "kind": "insert", container: ContainerPath, id: RecordId, number: number | null, after: string, } | { "kind": "duplicate", container: ContainerPath, id: RecordId, number: number | null, after: string, } | { "kind": "delete", container: ContainerPath, id: RecordId, number: number | null, } | { "kind": "bulk", container: ContainerPath, action: BulkAction, where: BulkWhere, count: number, });

/**
 * `change.list`: the pending changes, for the Changes drawer. Phase 3.
 */
export type ChangeList = { file: FileId, 
/**
 * Only changes with a lower `seq`: those that the answer before left out.
 */
before?: number, };

/**
 * The answer to `change.list`.
 */
export type ChangeListAnswer = { 
/**
 * Oldest first. With too many, the newest ones.
 */
changes: Array<ChangeEntry>, 
/**
 * How many older ones were left out. Absent means none.
 */
older?: number, 
/**
 * The change state that this describes.
 */
rev: number, 
/**
 * There is a step to undo.
 */
undoable: boolean, 
/**
 * There is a step to redo.
 */
redoable: boolean, };

/**
 * `change.redo`: does the last undone step again. Phase 3.
 */
export type ChangeRedo = { file: FileId, };

/**
 * `change.revert`: drops one pending change. Can be undone. Phase 3.
 */
export type ChangeRevert = { file: FileId, 
/**
 * From the answer to `change.add` or `change.list`.
 */
seq: number, 
/**
 * The `rev` of the answer in which the page saw the change: see [`ChangeAdd`].
 */
rev?: number, };

/**
 * `change.undo`: takes back the last step. Phase 3.
 */
export type ChangeUndo = { file: FileId, 
/**
 * From the answer to `change.add`: refused unless the last step is this change.
 */
seq?: number, };

/**
 * `changes.export`: the pending changes as a JSON list. Phase 3.
 */
export type ChangesExport = { file: FileId, };

/**
 * The answer to `changes.export`.
 */
export type ChangesExportAnswer = { 
/**
 * The id for `GET /download/<id>`. It works once and for a short time.
 */
download: string, };

/**
 * `changes.updated`: the pending changes of a file are different now. Sent to
 * all tabs. Phase 3.
 */
export type ChangesUpdated = { file: FileId, 
/**
 * The number of pending changes.
 */
count: number, 
/**
 * The new change state of the file.
 */
rev: number, 
/**
 * The records that may look different, or `null` for "any record".
 */
touched: Array<RecordId> | null, 
/**
 * There is a step to undo.
 */
undoable: boolean, 
/**
 * There is a step to redo.
 */
redoable: boolean, };

/**
 * A request: its name in `op`, and its fields beside it.
 */
export type ClientRequest = { "op": "hello" } & Hello | { "op": "prefs.get" } & PrefsGet | { "op": "prefs.set" } & PrefsSet | { "op": "fs.list" } & FsList | { "op": "fs.complete" } & FsComplete | { "op": "fs.recent" } & FsRecent | { "op": "fs.locate" } & FsLocate | { "op": "file.open" } & FileOpen | { "op": "file.close" } & FileClose | { "op": "file.reload" } & FileReload | { "op": "file.show" } & FileShow | { "op": "view.open" } & ViewOpen | { "op": "view.window" } & ViewWindow | { "op": "view.hint" } & ViewHint | { "op": "view.close" } & ViewClose | { "op": "tally.open" } & TallyOpen | { "op": "tally.close" } & TallyClose | { "op": "record.get" } & RecordGet | { "op": "profile.get" } & ProfileGet | { "op": "analyze" } & Analyze | { "op": "export" } & Export | { "op": "query.analyze" } & QueryAnalyze | { "op": "export.preview" } & ExportPreview | { "op": "cancel" } & Cancel | { "op": "session.list" } & SessionList | { "op": "session.open" } & SessionOpen | { "op": "session.create" } & SessionCreate | { "op": "session.rename" } & SessionRename | { "op": "session.duplicate" } & SessionDuplicate | { "op": "session.delete" } & SessionDelete | { "op": "session.save" } & SessionSave | { "op": "session.mend" } & SessionMend | { "op": "index.list" } & IndexList | { "op": "index.create" } & IndexCreate | { "op": "index.rebuild" } & IndexRebuild | { "op": "index.stop" } & IndexStop | { "op": "index.delete" } & IndexDelete | { "op": "stages.get" } & StagesGet | { "op": "stages.change" } & StagesChange | { "op": "stages.text" } & StagesText | { "op": "storage.get" } & StorageGet | { "op": "storage.clear" } & StorageClear | { "op": "change.add" } & ChangeAdd | { "op": "change.undo" } & ChangeUndo | { "op": "change.redo" } & ChangeRedo | { "op": "change.discard" } & ChangeDiscard | { "op": "change.revert" } & ChangeRevert | { "op": "change.list" } & ChangeList | { "op": "changes.export" } & ChangesExport | { "op": "bulk.preview" } & BulkPreview | { "op": "container.find" } & ContainerFind | { "op": "container.named" } & ContainerNamed | { "op": "save" } & Save | { "op": "save.as" } & SaveAs | { "op": "schema.infer" } & SchemaInfer;

/**
 * An offer of the completion list.
 */
export type Completion = { label: string, kind: CompletionKind, 
/**
 * The text at the right of the row; may be empty.
 */
detail: string, 
/**
 * Replaces the text between `from` and `to`.
 */
insert: string, from: number, to: number, };

/**
 * What a completion is. `record` is a `$` name, `type` a type or format after
 * `is`. Only for a query: `method`, and `query` for a whole one.
 */
export type CompletionKind = "field" | "function" | "record" | "operator" | "value" | "type" | "method" | "query";

/**
 * `container.find`: the path in the file on the disk of an array or object that is shown in
 * a record with pending changes. For any other record the page knows it. Phase 3.
 */
export type ContainerFind = { file: FileId, container: ContainerPath, record: RecordId, 
/**
 * As the record looks now. Empty: the record itself.
 */
path: ValuePath, 
/**
 * The `rev` of the answer in which the page saw the record: see [`ChangeAdd`].
 */
rev?: number, };

/**
 * The answer to `container.find` and `container.named`. A value that is not in the file: error `container_gone`.
 */
export type ContainerFindAnswer = { container: ContainerPath, };

/**
 * The indexes of a container: the answer to `index.list`, and the event
 * `index.updated`.
 */
export type ContainerIndexes = { file: FileId, container: ContainerPath, 
/**
 * The index of where each record starts.
 */
records: IndexInfo, 
/**
 * The indexes on fields, in the order in which they were asked for.
 */
fields: Array<FieldIndexInfo>, 
/**
 * Why no field can be indexed here. Absent when one can.
 */
refused?: IndexRefused, };

/**
 * `container.named`: where the array or object with this name is, in the object that a document
 * is. For a page that has a list open while the file is read again: see [`OpenFile::moved`]. When
 * the name stands twice, the member counts that also a path with the name leads to.
 *
 * [`OpenFile::moved`]: super::OpenFile::moved
 */
export type ContainerNamed = { file: FileId, name: string, };

/**
 * The way from the file down to a container. Empty for the file itself.
 * Otherwise the first step is a record id, as text, and the others are keys
 * and positions: `["8421376", "items", 3]`.
 */
export type ContainerPath = Array<PathStep>;

/**
 * 1 is towards the end of the file, -1 towards its start.
 */
export type Direction = 1 | -1;

/**
 * A syntax error in a single document. Nothing after it can be shown.
 */
export type DocumentError = { 
/**
 * The offset of the fault in the file, in bytes.
 */
offset: number, reason: string, 
/**
 * The start of the file's text from `offset` on. Bytes that are not UTF-8
 * are `�`. Empty at the end of the file.
 */
context: string, };

/**
 * An answer without fields.
 */
export type Empty = Record<symbol, never>;

/**
 * The codes of section 17 of the design spec, and `cancelled` of section 12.
 *
 * - `not_found`: there is no file at the path.
 * - `no_permission`: the file may not be read.
 * - `is_folder`: `file.open` was given a folder.
 * - `encoding`: the file is not UTF-8.
 * - `bad_id`: the record is no longer there.
 * - `container_gone`: the container was replaced or deleted.
 * - `filter`: the filter does not parse.
 * - `regex`: the filter has a regular expression that is not supported.
 * - `query`: the query does not parse, or it does not tell the columns of a table.
 * - `schema`: the schema does not parse.
 * - `schema_ref`: the schema refers to something outside itself.
 * - `counting`: a bulk change came before the count was complete.
 * - `too_large`: the record is too large to edit, duplicate or copy.
 * - `changed`: the file changed on disk, so it is not saved.
 * - `no_space`: there is not enough free space to save.
 * - `cannot_replace`: the file has several hard links, or its folder accepts no
 *   new file.
 * - `locked`: another program holds the file.
 * - `write_failed`: writing failed midway. The file is unchanged.
 * - `exists`: the target of an export or of Save as exists.
 * - `upload`: an upload failed.
 * - `internal`: something went wrong inside bigjson.
 * - `outside_root`: nothing sends it now. A file of a session that waits for a word of
 *   the user has `held` or `link` in `missing`, and no code.
 * - `saving`: the file is being saved.
 * - `bad_request`: the message cannot be read, its `op` is not known, or a field
 *   is missing or has the wrong type. A fault of the page, not of the user. If
 *   the message had no readable `id`, the event has no `re`.
 * - `not_open`: the file or view that the request names is not open.
 * - `read_failed`: the system reported an error while a file was read. The
 *   message has the system's reason.
 * - `cancelled`: the request was stopped with `cancel`.
 * - `session_busy`: another bigjson has the session open.
 * - `session_damaged`: the state of the session cannot be read.
 * - `no_session`: the request needs an open session.
 * - `busy`: something runs that the request would stop, or the session is open; for a
 *   download, too many of them wait already.
 * - `bad_name`: a session cannot have this name.
 * - `index_refused`: an index cannot be made or kept.
 * - `change_refused`: a change cannot be made: the new text is not JSON, the record is
 *   marked deleted or broken, there is no room.
 * - `unsaved`: the open session cannot be written, so what has changed in it would be lost.
 *   The answer that asks for `force`, as `busy` does.
 * - `stage_refused`: a stage cannot be added or changed, or is no longer there.
 */
export type ErrorCode = "not_found" | "no_permission" | "is_folder" | "encoding" | "bad_id" | "container_gone" | "filter" | "regex" | "query" | "schema" | "schema_ref" | "counting" | "too_large" | "changed" | "no_space" | "cannot_replace" | "locked" | "write_failed" | "exists" | "upload" | "internal" | "outside_root" | "saving" | "bad_request" | "not_open" | "read_failed" | "cancelled" | "session_busy" | "session_damaged" | "no_session" | "busy" | "bad_name" | "index_refused" | "stage_refused" | "change_refused" | "unsaved";

/**
 * `error`: a request failed, or something went wrong by itself. Phase 1.
 */
export type ErrorReport = { 
/**
 * The `id` of the request that failed. Absent when no request did.
 */
re?: number, code: ErrorCode, 
/**
 * A sentence for the user.
 */
message: string, view?: ViewId, file?: FileId, 
/**
 * What to underline in the text of a filter or a query. Only with the codes
 * `filter`, `regex` and `query`.
 */
span?: TextRange, 
/**
 * The place in `within` of the filter that is wrong, from 0; `span` counts in its
 * text. Absent: it is `text`, or no stage is concerned.
 */
link?: number, };

/**
 * `export`: writes the records that match the view's spec, or what a query makes of
 * them. Phase 2; queries and tables from phase 2y.
 */
export type Export = { view: ViewId, 
/**
 * Views of other files, whose records come behind those of `view`, in this order.
 */
more?: Array<ViewId>, format: ExportFormat, 
/**
 * Absent: the answer has a download.
 */
path?: string, 
/**
 * Replace the target if it exists. Absent means no: error `exists`.
 */
overwrite?: boolean, 
/**
 * Absent, blank or `$`: the records as they are, or for a table a query that is
 * made from the field profile.
 */
query?: string, 
/**
 * Absent means `"omit"`.
 */
missing?: MissingValue, 
/**
 * Put a `'` before a text cell that a spreadsheet would run. Absent means yes.
 */
guard?: boolean, 
/**
 * Begin a table with the mark that Excel needs to read UTF-8. Absent means no.
 */
excel?: boolean, };

/**
 * The answer to `export`: the numbers with either `path` or `download`.
 *
 * - `path`: the full path of the file written.
 * - `download`: the id for `GET /download/<id>`. It works once and for a short
 *   time.
 */
export type ExportAnswer = { 
/**
 * The number of records written; with a query, of its outputs.
 */
records: number, 
/**
 * The number of broken records left out: of a JSON array, of a table, and with a
 * query.
 */
skipped: number, 
/**
 * The number of records that are missing for their size or their work: those that
 * the filter could not test, also without a query, and those that the query could
 * not finish.
 */
failed: number, 
/**
 * The number of the first of these.
 */
firstFailed?: number, } & ({ "path": string } | { "download": string });

/**
 * The formats of an export. `jsonl` has one output on each line, `json` is one
 * array. `csv` and `tsv` are tables: a line of names, and a line for each output.
 */
export type ExportFormat = "jsonl" | "json" | "csv" | "tsv";

/**
 * `export.preview`: the beginning of what an `export` with the same fields would
 * write. Phase 2y.
 */
export type ExportPreview = { view: ViewId, format: ExportFormat, 
/**
 * As in `export`.
 */
query?: string, 
/**
 * As in `export`.
 */
missing?: MissingValue, 
/**
 * As in `export`.
 */
guard?: boolean, };

/**
 * The answer to `export.preview`.
 */
export type ExportPreviewAnswer = { 
/**
 * Ends with `…` when an output was cut.
 */
text: string, 
/**
 * The number of outputs in `text`.
 */
outputs: number, 
/**
 * The number of records that were looked at.
 */
looked: number, 
/**
 * The number of broken records among them that were left out.
 */
skipped: number, 
/**
 * The number of records that are missing for their size or their work, as in the
 * answer to `export`: those among the ones looked at that the query could not
 * finish, and those up to there that the filter could not test. The latter are not in
 * `looked`.
 */
failed: number, end: PreviewEnd, };

/**
 * A field that occurs in the sample.
 */
export type Field = { 
/**
 * Path text as in Conditions, such as `user.email` or `items[].price`.
 */
path: string, 
/**
 * The field is inside an array.
 */
inArray: boolean, 
/**
 * The share of records that have the field. Inside an array: the share of
 * the objects around it that have it.
 */
presence: number, 
/**
 * The types seen, most frequent first.
 */
types: Array<TypeShare>, 
/**
 * The most frequent values, most frequent first. Empty when there are too
 * many different ones.
 */
top: Array<ValueShare>, 
/**
 * Absent when no number was seen.
 */
numbers?: NumberStats, 
/**
 * The format that most of the field's texts fit. Absent when there is none.
 */
format?: FormatShare, };

/**
 * The index of one field.
 */
export type FieldIndexInfo = { 
/**
 * The path, as in the field list.
 */
path: string, state: IndexState, 
/**
 * The part that is done, from 0 to 1.
 */
share: number, 
/**
 * On the disk. 0 when it is only in memory.
 */
bytes: number, 
/**
 * In milliseconds since 1970, UTC. `null` until it is saved.
 */
builtAt: number | null, 
/**
 * Why it has failed, as a sentence for the user.
 */
message?: string, };

/**
 * The answer to `file.open`, `file.reload` and `save.as`.
 */
export type FileAnswer = { file: OpenFile, };

/**
 * What happened to a file on disk.
 *
 * - `grown`: records were added at the end.
 * - `changed`: it is not the same file any more.
 * - `gone`: there is no file at the path.
 */
export type FileChange = "grown" | "changed" | "gone";

/**
 * `file.changed`: another program changed the file on disk. Phase 1.
 */
export type FileChanged = { file: FileId, what: FileChange, 
/**
 * The number of records added, for `grown`.
 */
added?: number, 
/**
 * The original bytes can still be read, so Save as is possible.
 */
canSaveAs: boolean, };

/**
 * `file.close`: closes a file for all tabs. Its pending changes are lost. Phase 1.
 */
export type FileClose = { file: FileId, 
/**
 * The `rev` of the pending changes that may be lost. Absent, or an older one, while
 * there are some: error `busy`.
 */
drop?: number, };

/**
 * What was counted in a file.
 */
export type FileCount = { file: FileId, 
/**
 * The change state that was counted.
 */
rev: number, matched: number, 
/**
 * The bytes that the matches take in the file.
 */
bytes: number, 
/**
 * The records that were tested.
 */
checked: number, done: boolean, 
/**
 * It cannot be counted: it cannot be read, or it is not open. Absent means no.
 */
failed?: boolean, };

/**
 * The number of an open file, given by the server.
 */
export type FileId = number;

/**
 * How the content of a file is read: `jsonl` has one record on each line,
 * `json` is a single document.
 */
export type FileKind = "jsonl" | "json";

/**
 * `file.open`: opens a file, or finds the one that is open already. Phase 1.
 */
export type FileOpen = { path: string, 
/**
 * Absent: the content and the name decide.
 */
as?: FileKind, };

/**
 * `file.reload`: reads the file again from disk, also as another kind. Its
 * pending changes are lost. Phase 1.
 */
export type FileReload = { file: FileId, 
/**
 * As in `file.close`.
 */
drop?: number, 
/**
 * Absent: the kind stays.
 */
as?: FileKind, };

/**
 * `file.show`: shows the file in its folder, on the screen of the computer on which bigjson
 * runs. Refused for a page on another computer, and for a copy in a folder of bigjson.
 */
export type FileShow = { file: FileId, };

/**
 * `files.updated`: a file was opened, closed, reloaded, or saved under another
 * name, or the new part of a file that grew is indexed. Sent to all tabs, because
 * they share the open files. Phase 1.
 */
export type FilesUpdated = { 
/**
 * All open files, as in the answer to `hello`.
 */
files: Array<OpenFile>, };

/**
 * Why filter text is not a condition, or a text is no query.
 */
export type FilterError = { start: number, 
/**
 * After the last character. Equal to `start` when something is missing at
 * the end.
 */
end: number, 
/**
 * Without the column: the UI adds it.
 */
message: string, };

export type FilterJoin = "and" | "or";

/**
 * A node of a filter, as the popup shows it. `start` and `end` are its place in the text; a
 * row and a level have their `not` in it, code has not.
 */
export type FilterNode = { start: number, end: number, 
/**
 * The result is turned around. Absent means no.
 */
not?: boolean, } & ({ "kind": "level", join: FilterJoin, nodes: Array<FilterNode>, } | { "kind": "row", field: string, op: string, right: Array<FilterValue>, } | { "kind": "code", text: string, });

/**
 * A value, or the other field, of a row.
 */
export type FilterValue = { is: FilterValueKind, 
/**
 * As it is written.
 */
text: string, 
/**
 * Of a text: without its quotes and escapes.
 */
plain?: string, };

export type FilterValueKind = "text" | "number" | "bool" | "null" | "date" | "pattern" | "kind" | "field";

/**
 * The filter in the popup: as its text, or as levels and rows.
 */
export type FilterView = "code" | "tree";

/**
 * A format with the share of the field's texts that fit it.
 */
export type FormatShare = { 
/**
 * As after `is` in Conditions, such as `email`.
 */
name: string, share: number, };

/**
 * `fs.complete`: completes a path that is being typed. Phase 1.
 */
export type FsComplete = { prefix: string, };

/**
 * The answer to `fs.complete`.
 */
export type FsCompleteAnswer = { 
/**
 * Full paths. That of a folder ends with the separator.
 */
paths: Array<string>, };

/**
 * A file or folder in the answer to `fs.list`.
 */
export type FsEntry = { name: string, kind: FsKind, 
/**
 * In bytes. `null` for a folder, and when it cannot be read.
 */
size: number | null, 
/**
 * In milliseconds since 1970, UTC, as `File.lastModified` in a browser.
 * `null` when it cannot be read.
 */
mtime: number | null, };

/**
 * What a path leads to, after following links.
 */
export type FsKind = "file" | "folder";

/**
 * `fs.list`: lists a folder. Phase 1.
 */
export type FsList = { 
/**
 * The folder. An empty text means the folder bigjson was started in.
 */
path: string, 
/**
 * List every file, not only JSON-like ones.
 */
all: boolean, };

/**
 * The answer to `fs.list`.
 */
export type FsListAnswer = { 
/**
 * The full path of the folder.
 */
path: string, 
/**
 * The folder around it, or `null` if there is none that may be listed.
 */
parent: string | null, entries: Array<FsEntry>, 
/**
 * There are more entries than were sent.
 */
cut: boolean, };

/**
 * `fs.locate`: looks for a file that was dropped on the page. Phase 1.
 */
export type FsLocate = { name: string, size: number, 
/**
 * `File.lastModified` of the browser: milliseconds since 1970, UTC.
 */
mtime: number, 
/**
 * SHA-256 of the start of the file, as 64 lower-case hex digits.
 */
head?: string, 
/**
 * SHA-256 of the end of the file, in the same form.
 */
tail?: string, };

/**
 * The answer to `fs.locate`.
 */
export type FsLocateAnswer = { matches: Array<LocatedFile>, 
/**
 * The hashes were compared. If `false`, the user confirms the match.
 */
sure: boolean, };

/**
 * `fs.recent`: the files opened last. Phase 1.
 */
export type FsRecent = Record<symbol, never>;

/**
 * The answer to `fs.recent`.
 */
export type FsRecentAnswer = { 
/**
 * Newest first.
 */
files: Array<RecentFile>, };

export type Held = "held" | "link";

/**
 * `hello`: the first request of a page. Phase 1.
 */
export type Hello = Record<symbol, never>;

/**
 * The answer to `hello`.
 */
export type HelloAnswer = { 
/**
 * The version of bigjson. If it is not the page's own, the page reloads once.
 */
version: string, 
/**
 * A random name for this run of the server.
 */
run: string, limits: Limits, 
/**
 * The files that are open already, in the order they were opened.
 */
files: Array<OpenFile>, 
/**
 * A folder given on the command line: the file dialog opens there.
 */
openDialog?: string, 
/**
 * The named session that is open. Absent when there is none.
 */
session?: OpenSession, 
/**
 * How `file.show` shows a file. Absent when this page may not ask for it: it is on
 * another computer, or nothing here can show a folder.
 */
showsFile?: ShowsFile, };

/**
 * A text to mark in the records of a view (Conditions reference, section 9).
 */
export type Highlight = { "kind": "text", text: string, ignoreCase: boolean, } | { "kind": "pattern", pattern: string, flags: string, };

/**
 * A filter or a query in its history.
 */
export type HistoryEntry = { text: string, starred: boolean, };

/**
 * What a file is recognised by.
 */
export type Identity = { 
/**
 * In bytes.
 */
size: number, 
/**
 * In milliseconds since 1970, UTC.
 */
mtime: number, 
/**
 * SHA-256 of the start of the file, as 64 lower-case hex digits.
 */
head: string, 
/**
 * SHA-256 of the end of the file, in the same form.
 */
tail: string, };

/**
 * `index.create`: indexes fields. One that was stopped or has failed goes on; one that
 * is ready stays as it is.
 */
export type IndexCreate = { file: FileId, container: ContainerPath, 
/**
 * Paths as in the field list. For `items[].price` the field `items` is indexed.
 */
fields: Array<string>, };

/**
 * `index.delete`: deletes indexes on fields.
 */
export type IndexDelete = { file: FileId, container: ContainerPath, fields: Array<string>, };

export type IndexInfo = { state: IndexState, 
/**
 * The part that is done, from 0 to 1.
 */
share: number, 
/**
 * On the disk. 0 when it is only in memory.
 */
bytes: number, 
/**
 * In milliseconds since 1970, UTC. `null` until it is saved.
 */
builtAt: number | null, 
/**
 * Why it has failed, as a sentence for the user.
 */
message?: string, };

/**
 * `index.list`: the indexes of a container.
 */
export type IndexList = { file: FileId, container: ContainerPath, };

/**
 * `index.progress`: how far a container is indexed. Phase 1.
 */
export type IndexProgress = { file: FileId, container: ContainerPath, 
/**
 * The bytes of the container indexed so far. With `done: true` it is the size
 * of the container, so the `end` of the view is its `start` plus `bytes`.
 */
bytes: number, 
/**
 * The records found so far.
 */
records: number, done: boolean, 
/**
 * The bytes of the container, as soon as its end is known, also before
 * `done`. Absent until then.
 */
size?: number, };

/**
 * `index.rebuild`: deletes all indexes of a file and reads it again, as `file.reload`
 * does. The fields that were indexed are indexed anew.
 */
export type IndexRebuild = { file: FileId, 
/**
 * As in `file.close`.
 */
drop?: number, };

/**
 * - `session`: no session is open, and an index is kept in one.
 * - `small`: filters on so small a container are fast without an index.
 * - `inside`: the container lies in a record of a JSONL file.
 */
export type IndexRefused = "session" | "small" | "inside";

/**
 * - `building`: also when it waits for its turn, or follows a file that grew.
 * - `ready`: it is used.
 * - `stopped`: the user stopped it. What is built is used.
 * - `failed`: see `message`.
 */
export type IndexState = "building" | "ready" | "stopped" | "failed";

/**
 * `index.stop`: stops the building of indexes. What is built stays.
 */
export type IndexStop = { file: FileId, container: ContainerPath, };

/**
 * Whether more of standard input can come.
 */
export type InputState = "arriving" | "ended";

/**
 * A kind of violation and the number of records that have it.
 */
export type KindCount = { 
/**
 * Such as `user.email · format`. `null` for "other kinds": all that are not
 * counted separately.
 */
kind: string | null, count: number, };

/**
 * The limits that the UI must know, so that it does not repeat their numbers.
 * Sizes are in bytes.
 */
export type Limits = { 
/**
 * The highest `count` of `view.window`.
 */
windowRecords: number, 
/**
 * The largest record or value that is sent whole when it is opened.
 */
openWhole: number, 
/**
 * The largest record or value for `full` in `record.get`, for copying.
 */
copy: number, 
/**
 * The largest record that can be edited as JSON.
 */
rawEdit: number, 
/**
 * The largest record that can be duplicated.
 */
duplicate: number, 
/**
 * The most ids in `keep` of `view.hint`.
 */
keepIds: number, 
/**
 * How much of a file's start, and of its end, the hashes `head` and `tail`
 * cover. For a shorter file both cover all of it.
 */
hash: number, 
/**
 * The largest message, in either direction.
 */
message: number, };

/**
 * A match in the answer to `fs.locate`.
 */
export type LocatedFile = { path: string, };

/**
 * A member of an object container, for the sidebar and the "Zoom in" chips.
 */
export type Member = { id: RecordId, 
/**
 * The name, unescaped.
 */
key: string, type: ValueType, 
/**
 * The number of items or members. `null` for a value that is neither an array
 * nor an object, and while the index has not reached the end of the value.
 */
children: number | null, };

/**
 * - `open`: try again, or open one that is held.
 * - `move`: the file is somewhere else now.
 * - `remove`: take them out of the session.
 */
export type MendHow = "open" | "move" | "remove";

/**
 * A file of the session that is not open.
 */
export type MissingFile = { path: string, name: string, 
/**
 * `not_found`, `no_permission`, `encoding`, `read_failed` and so on. `held`: somebody
 * else named this file. `link`: the session is the user's own, and a link leads to a file
 * out of its project now. For both, the user has not said yet that it may be opened.
 */
why: MissingWhy, message: string, };

/**
 * What stands for a value that is not there: `"omit"`, or `{"value": …}` with JSON
 * text, such as `{"value": "null"}`.
 */
export type MissingValue = "omit" | { "value": string };

export type MissingWhy = ErrorCode | Held;

/**
 * The numbers seen in a field. Each is the text of a number that occurs in the
 * sample, exactly as it is written in the file, so that no digit is lost. The UI
 * formats it for display, without turning it into a JavaScript number when that
 * would change it.
 */
export type NumberStats = { min: string, median: string, 
/**
 * 95% of the numbers are not above it.
 */
p95: string, max: string, 
/**
 * `median` and `p95` are estimates. Absent means no.
 */
estimated?: boolean, };

/**
 * An open file.
 */
export type OpenFile = { id: FileId, 
/**
 * The full path.
 */
path: string, 
/**
 * For display: the last part of the path, or, for a copy, the name it was
 * dropped with.
 */
name: string, kind: FileKind, 
/**
 * Whether the file is a list of records. `object`: it is looked at on its own, and no other
 * file can be in view beside it.
 */
holds: ViewKind, 
/**
 * In bytes, as on disk.
 */
size: number, 
/**
 * The number of pending changes.
 */
pending: number, 
/**
 * The number of records in the file, without pending changes. `null` until
 * the file is indexed; `index.progress` has the number so far.
 */
records: number | null, 
/**
 * Only for the copy of standard input. Closing that one deletes it.
 */
input?: InputState, 
/**
 * What its indexes on fields take on the disk, in bytes. Absent when there are
 * none. Closing the file deletes them.
 */
indexes?: number, 
/**
 * How often it was read again and was another one: a record id, and so a container path,
 * leads elsewhere since. What had a name is found by `container.named`. A save is not
 * counted, it tells the new ids. Absent: never.
 */
moved?: number, };

/**
 * The session that is open.
 */
export type OpenSession = { id: SessionId, name: string, 
/**
 * The folder of sessions, only when it was given with `--session-dir`.
 */
folder?: string, 
/**
 * What was on the screen when the session was used last.
 */
view: SessionView, 
/**
 * Its files that are not open, and why.
 */
missing: Array<MissingFile>, 
/**
 * The paths of the open files that were another file than the saved state says when
 * the session opened them, so that the places in them can differ. Left out when
 * there are none, or when nobody can tell.
 */
changed?: Array<string>, };

/**
 * A large record in parts.
 */
export type Outline = { 
/**
 * Texts and stubs in order. Joined, with each stub in the place of its
 * value, they are the text of the record.
 */
parts: Array<OutlinePart>, 
/**
 * The outline ends early: there are too many members.
 */
cut: boolean, };

/**
 * A piece of the record's text, or a stub.
 */
export type OutlinePart = string | Stub;

/**
 * One step of a path: the position of an array item, from 0, or a key.
 */
export type PathStep = number | string;

/**
 * The answer to `prefs.get`: all preferences, and the histories of filters and
 * queries.
 * Recent files are not here: `fs.recent` answers with them.
 */
export type Prefs = { 
/**
 * `null` until the user has chosen one: the system decides.
 */
theme: Theme | null, wrap: boolean, colours: boolean, 
/**
 * The depth that records open to. `null` means "All".
 */
depth: number | null, 
/**
 * How the popup shows the filter.
 */
filterView: FilterView, 
/**
 * The filters used, newest first.
 */
history: Array<HistoryEntry>, 
/**
 * The queries used, newest first.
 */
queries: Array<HistoryEntry>, };

/**
 * `prefs.get`: reads all preferences. Phase 1.
 */
export type PrefsGet = Record<symbol, never>;

/**
 * `prefs.set`: stores one preference. `key` is the name of a field of the
 * answer to `prefs.get`, and `value` its new value. The histories change in
 * steps instead, so that two tabs do not overwrite each other's filters.
 * Phase 1; the history from phase 2, that of queries from phase 2y.
 *
 * - `historyUse`: a filter was used. It comes first, and keeps its star if it
 *   was there already. The oldest ones without a star are dropped when there are
 *   too many.
 * - `historyStar`: sets or takes away the star of a filter, which stays in its
 *   place. For a text that is not in the list it does nothing.
 * - `historyClear`: drops every filter without a star.
 * - `queryUse`, `queryStar`, `queryClear`: the same for the queries.
 */
export type PrefsSet = { "key": "theme", "value": Theme } | { "key": "wrap", "value": boolean } | { "key": "colours", "value": boolean } | { "key": "depth", "value": number | null } | { "key": "filterView", "value": FilterView } | { "key": "historyUse", "value": string } | { "key": "historyStar", "value": HistoryEntry } | { "key": "historyClear", "value": Empty } | { "key": "queryUse", "value": string } | { "key": "queryStar", "value": HistoryEntry } | { "key": "queryClear", "value": Empty };

/**
 * Why a preview ends: `all` records of the view were looked at, a `limit` was
 * reached, or the `time` was up while the next match was still looked for.
 */
export type PreviewEnd = "all" | "limit" | "time";

/**
 * `profile.get`: the fields of a container, taken from a sample. The answer
 * comes when there is a profile. Phase 1; suggestions from phase 2.
 */
export type ProfileGet = { file: FileId, container: ContainerPath, 
/**
 * Other files, whose records are sampled together with those of `file`. `container` is
 * empty then. The records of a file that is one object are the values of its keys, and the
 * answer has no `members`.
 */
more?: Array<FileId>, };

/**
 * The answer to `profile.get`. Every share is a number from 0 to 1.
 */
export type ProfileGetAnswer = { 
/**
 * The fields of the records, depth first, in the order they were first seen.
 */
fields: Array<Field>, 
/**
 * The members of an object container. Absent for a list, and for an object
 * with too many members.
 */
members?: Array<Member>, 
/**
 * Conditions worth trying, in the order of the groups. Empty in phase 1.
 */
suggestions: Array<Suggestion>, 
/**
 * The number of records in the sample.
 */
sampled: number, 
/**
 * The sample holds every record of the container, so its shares are exact:
 * the UI does not mark them with `≈`.
 */
whole: boolean, 
/**
 * Fields were left out because there are too many. Absent means no.
 */
partly?: boolean, };

/**
 * `profile.ready`: `profile.get` has a first or a better answer. Phase 1.
 */
export type ProfileReady = { file: FileId, container: ContainerPath, };

/**
 * `query.analyze`: reads the text of a query for the editor. Positions as in
 * `analyze`. Phase 2y.
 */
export type QueryAnalyze = { file: FileId, container: ContainerPath, text: string, cursor: number, 
/**
 * For a table, a query whose columns the text does not tell is an error.
 */
format?: ExportFormat, };

/**
 * The answer to `query.analyze`.
 */
export type QueryAnalyzeAnswer = { 
/**
 * In order, without the white space between them.
 */
tokens: Array<Token>, 
/**
 * `null` when the text can be read, and when it holds no query. An error that is
 * about no place goes from 0 to 0.
 */
error: FilterError | null, 
/**
 * What may be inserted at the cursor, best first.
 */
completions: Array<Completion>, 
/**
 * The names of the columns, when the text tells them.
 */
columns?: Array<string>, 
/**
 * Each record is built in memory as a whole, which is slower.
 */
whole: boolean, };

/**
 * A file in the answer to `fs.recent`.
 */
export type RecentFile = { path: string, name: string, 
/**
 * In bytes. `null` when the file cannot be read now.
 */
size: number | null, 
/**
 * In milliseconds since 1970, UTC. `null` when the file cannot be read now.
 */
mtime: number | null, };

/**
 * `record.get`: the text of a record, or of a value inside it. Phase 1.
 */
export type RecordGet = { file: FileId, container: ContainerPath, 
/**
 * The id of the record. It is not called `id`, because that is the number of
 * the request in the same JSON object.
 */
record: RecordId, 
/**
 * Absent: the whole record.
 */
path?: ValuePath, 
/**
 * Always the whole text, up to `copy` of the limits. Absent means no.
 */
full?: boolean, };

/**
 * The answer to `record.get`: `rev` with either `text` or `outline`.
 *
 * - `text`: the whole text, or only its start if `cut` is there.
 * - `outline`: the record or value is too large to send whole.
 */
export type RecordGetAnswer = { 
/**
 * The change state of the file that the text shows.
 */
rev: number, 
/**
 * The size of the whole record, or of the whole value at `path`.
 */
bytes: number, 
/**
 * `text` holds only the start: of a text value too large to open, or of a
 * broken record too large to send whole. Absent means no.
 */
cut?: boolean, 
/**
 * Whether the record is valid, also when `path` names a value inside it.
 * `null` when it is not checked yet.
 */
valid: boolean | null, 
/**
 * Why the record is broken.
 */
reason?: string, } & ({ "text": string } | { "outline": Outline });

/**
 * The id of a record: `8421376` for a record of the file, `8421376+2` for one
 * inserted after it, `start+1` for one inserted at the start. A `+` marks an
 * inserted record. The UI never computes with ids.
 */
export type RecordId = string;

/**
 * What pending changes have done to a record.
 */
export type RecordState = "edited" | "inserted" | "deleted";

/**
 * A request as it travels: `{"id": 7, "op": "view.window", …}`.
 */
export type RequestMessage = { 
/**
 * Chosen by the page, different for each request of a connection.
 */
id: number, } & ({ "op": "hello" } & Hello | { "op": "prefs.get" } & PrefsGet | { "op": "prefs.set" } & PrefsSet | { "op": "fs.list" } & FsList | { "op": "fs.complete" } & FsComplete | { "op": "fs.recent" } & FsRecent | { "op": "fs.locate" } & FsLocate | { "op": "file.open" } & FileOpen | { "op": "file.close" } & FileClose | { "op": "file.reload" } & FileReload | { "op": "file.show" } & FileShow | { "op": "view.open" } & ViewOpen | { "op": "view.window" } & ViewWindow | { "op": "view.hint" } & ViewHint | { "op": "view.close" } & ViewClose | { "op": "tally.open" } & TallyOpen | { "op": "tally.close" } & TallyClose | { "op": "record.get" } & RecordGet | { "op": "profile.get" } & ProfileGet | { "op": "analyze" } & Analyze | { "op": "export" } & Export | { "op": "query.analyze" } & QueryAnalyze | { "op": "export.preview" } & ExportPreview | { "op": "cancel" } & Cancel | { "op": "session.list" } & SessionList | { "op": "session.open" } & SessionOpen | { "op": "session.create" } & SessionCreate | { "op": "session.rename" } & SessionRename | { "op": "session.duplicate" } & SessionDuplicate | { "op": "session.delete" } & SessionDelete | { "op": "session.save" } & SessionSave | { "op": "session.mend" } & SessionMend | { "op": "index.list" } & IndexList | { "op": "index.create" } & IndexCreate | { "op": "index.rebuild" } & IndexRebuild | { "op": "index.stop" } & IndexStop | { "op": "index.delete" } & IndexDelete | { "op": "stages.get" } & StagesGet | { "op": "stages.change" } & StagesChange | { "op": "stages.text" } & StagesText | { "op": "storage.get" } & StorageGet | { "op": "storage.clear" } & StorageClear | { "op": "change.add" } & ChangeAdd | { "op": "change.undo" } & ChangeUndo | { "op": "change.redo" } & ChangeRedo | { "op": "change.discard" } & ChangeDiscard | { "op": "change.revert" } & ChangeRevert | { "op": "change.list" } & ChangeList | { "op": "changes.export" } & ChangesExport | { "op": "bulk.preview" } & BulkPreview | { "op": "container.find" } & ContainerFind | { "op": "container.named" } & ContainerNamed | { "op": "save" } & Save | { "op": "save.as" } & SaveAs | { "op": "schema.infer" } & SchemaInfer);

/**
 * `save`: writes the pending changes into the file. Phase 3.
 */
export type Save = { file: FileId, 
/**
 * Save although the file has grown since it was opened. Absent: error `busy` then.
 */
force?: boolean, };

/**
 * The answer to `save`.
 */
export type SaveAnswer = { file: OpenFile, identity: Identity, 
/**
 * One for each view of this tab on the file.
 */
anchors: Array<Anchor>, };

/**
 * `save.as`: writes the file with its changes to another path. Phase 3.
 */
export type SaveAs = { file: FileId, path: string, 
/**
 * Replace the target if it exists. Absent means no: error `exists`.
 */
overwrite?: boolean, };

/**
 * `save.late`: another program has written to the old state of a file after a save had
 * taken its place. What it wrote is not in the saved file. Sent to all tabs, at most once
 * for each save. Phase 3.
 */
export type SaveLate = { file: FileId, };

/**
 * `save.progress`: how far a save is. Sent to all tabs. Phase 3.
 */
export type SaveProgress = { file: FileId, 
/**
 * Bytes written.
 */
written: number, 
/**
 * Bytes to write in all; may be an estimate.
 */
total: number, done: boolean, 
/**
 * With `done`: the file was not saved, and its changes are still pending. The tab that
 * asked gets the reason as the error of its request.
 */
failed?: boolean, 
/**
 * One for each view of the receiving tab on the file. Only with `done`, and not with
 * `failed`.
 */
anchors?: Array<Anchor>, };

/**
 * `schema.infer`: a schema made from the field profile. Phase 4.
 */
export type SchemaInfer = { file: FileId, container: ContainerPath, };

/**
 * The answer to `schema.infer`.
 */
export type SchemaInferAnswer = { 
/**
 * The text of the schema, indented.
 */
schema: string, 
/**
 * Fields were left out, because the text would be too long. Absent means no.
 */
partly?: boolean, };

export type SchemaShow = "violations" | "matches";

/**
 * The one value of each record in which a search looks. The name around it does not count,
 * names inside of it do.
 *
 * - `path`: a path of the filter language, such as `stock.berlin`. With `[*]`, any item. In an
 *   object it starts at the value of each member.
 * - `key`: only in an object: the value of the member with this key. In `tally.open`, whose files
 *   can be of both kinds, it is the field of this name in a file that is a list.
 */
export type SearchIn = { "path": string } | { "key": string };

/**
 * A message that the server sends by itself: `{"ev": "view.count", …}`.
 *
 * `view.records` and `error` can have a `re` too, so a reader looks for `ev`
 * first. Only a message without `ev` is an answer.
 */
export type ServerEvent = { "ev": "index.progress" } & IndexProgress | { "ev": "profile.ready" } & ProfileReady | { "ev": "view.count" } & ViewCount | { "ev": "tally.counts" } & TallyCounts | { "ev": "view.records" } & ViewRecords | { "ev": "changes.updated" } & ChangesUpdated | { "ev": "files.updated" } & FilesUpdated | { "ev": "file.changed" } & FileChanged | { "ev": "save.progress" } & SaveProgress | { "ev": "save.late" } & SaveLate | { "ev": "session.updated" } & SessionUpdated | { "ev": "index.updated" } & ContainerIndexes | { "ev": "stages.updated" } & StagesUpdated | { "ev": "error" } & ErrorReport;

/**
 * The top line: a record, a line in it from 0, and the pixels above the edge.
 */
export type SessionAnchor = { id: RecordId, line: number, px: number, };

/**
 * The schema check of a container. `filter` is then the filter to which the user goes back.
 */
export type SessionCheck = { 
/**
 * The check is on the screen, and not the filter.
 */
on?: boolean, 
/**
 * The text that the user has written. Absent: the inferred schema.
 */
schema?: string, show: SchemaShow, kind?: string, };

/**
 * `session.create`: makes a session and opens it.
 */
export type SessionCreate = { name: string, files: SessionFiles, 
/**
 * As in `session.open`. Only with `none`: with `current` nothing is closed.
 */
force?: boolean, };

/**
 * `session.delete`: deletes a session with its indexes and copies, and no file of
 * the user.
 */
export type SessionDelete = { session: SessionId, };

/**
 * `session.duplicate`: a new session with the same files, filters and indexed
 * fields. The indexes themselves are built when it is opened.
 */
export type SessionDuplicate = { session: SessionId, name: string, };

/**
 * The answer to `session.duplicate`.
 */
export type SessionDuplicateAnswer = { id: SessionId, };

/**
 * What a new session starts with: the files that are open now, or none.
 */
export type SessionFiles = "current" | "none";

/**
 * The name of a session's folder. It stays when the session is renamed. Taken from
 * the page only when it has the form of a folder name that bigjson makes; anything
 * else is `not_found` before the disk is touched.
 */
export type SessionId = string;

/**
 * A session in the list.
 */
export type SessionInfo = { id: SessionId, 
/**
 * For a damaged one: the name of its folder.
 */
name: string, state: SessionState, 
/**
 * The number of its files.
 */
files: number, 
/**
 * The names of the first three.
 */
first: Array<string>, 
/**
 * How many of its files came through a pipe: there is no other copy of these.
 */
piped: number, 
/**
 * Everything in its folder, in bytes.
 */
bytes: number, 
/**
 * In milliseconds since 1970, UTC.
 */
usedAt: number, };

/**
 * `session.list`: the sessions in the folder of sessions.
 */
export type SessionList = Record<symbol, never>;

/**
 * The answer to `session.list`.
 */
export type SessionListAnswer = { 
/**
 * The folder that holds them, as a full path.
 */
folder: string, 
/**
 * The one that was used last comes first.
 */
sessions: Array<SessionInfo>, };

/**
 * `session.mend`: files of the session that are not open. All of them are done before
 * one `files.updated` and one `session.updated` follow.
 */
export type SessionMend = { 
/**
 * The paths in `missing`.
 */
files: Array<string>, how: MendHow, 
/**
 * Where the file is now. Only with `move`, and then `files` has one entry.
 */
path?: string, };

/**
 * `session.open`: closes all files and opens those of a session, for all tabs.
 */
export type SessionOpen = { 
/**
 * `null` leaves the session: no session and no file is open then.
 */
session: SessionId | null, 
/**
 * Stops the exports that run. Without it they are the reason for `busy`.
 */
force?: boolean, };

/**
 * The answer to `session.open` and `session.create`.
 */
export type SessionOpenAnswer = { session: OpenSession | null, };

/**
 * A container and the place in it.
 */
export type SessionPlace = { file: string, container: ContainerPath, 
/**
 * The filter that is applied.
 */
filter?: string, 
/**
 * The search that is applied to a list inside of a file. That of whole files is in `wanted`;
 * a state of an older bigjson can have one here for a file that is one object.
 */
search?: string, 
/**
 * As in `SessionWanted`.
 */
searchIn?: SearchIn, 
/**
 * The query of the last export of this container.
 */
query?: string, 
/**
 * The record at the top, when there is one.
 */
anchor?: SessionAnchor, 
/**
 * The same place as a share of the bytes, for when the record is gone.
 */
fraction: number, 
/**
 * Its tree. Absent when there is none. From the server, an empty `text` means that a message
 * had no room for the tree: the page asks for it with `stages.get`. From the page, that it
 * does not have it, and tells only where each stage was left.
 */
stages?: Array<SessionStage>, 
/**
 * The stage on the screen: `filter`, `anchor` and `fraction` are about it. Absent:
 * all records.
 */
stage?: StageId, 
/**
 * Its schema check. Absent: it was never used, or it is as it is at first.
 */
check?: SessionCheck, };

/**
 * `session.rename`.
 */
export type SessionRename = { session: SessionId, name: string, };

/**
 * `session.save`: what this tab shows. The newest one of all tabs counts.
 */
export type SessionSave = { 
/**
 * The session that the tab means. For another one than the open one, nothing is
 * done: the tab has not heard yet of a switch. Absent: the open one.
 */
session?: SessionId, view: SessionView, };

/**
 * A stage with the place at which it was left. The other fields are those of `Stage`.
 */
export type SessionStage = { id: StageId, parent?: StageId, name?: string, text: string, rest?: boolean, anchor?: SessionAnchor, 
/**
 * 0 for a stage that was never shown.
 */
fraction: number, };

/**
 * - `free`: it can be opened.
 * - `open`: it is the one that is open here.
 * - `elsewhere`: another bigjson has it open.
 * - `damaged`: its state cannot be read. It can only be deleted.
 */
export type SessionState = "free" | "open" | "elsewhere" | "damaged";

/**
 * What a session takes.
 */
export type SessionStorage = { id: SessionId, name: string, state: SessionState, usedAt: number, recordIndexes: number, fieldIndexes: number, copies: number, };

/**
 * `session.updated`: another session is open, or none, or it has another name or
 * other missing files. Sent to all tabs, after `files.updated`.
 */
export type SessionUpdated = { session: OpenSession | null, };

/**
 * What a tab shows. Files are named by their full paths, as in `OpenFile`.
 */
export type SessionView = { 
/**
 * The file on the screen.
 */
active: string | null, 
/**
 * The containers that were looked at, at most 20 for each file, the newest
 * first. The first one of a file is the one that it shows. The file on the screen can
 * have 21: its list of the whole file stays when 20 lists with stages take all the room.
 */
places: Array<SessionPlace>, 
/**
 * The files in view, in the order of the list. Absent: `active` alone.
 */
chosen?: Array<string>, 
/**
 * What narrows all open files, lists and objects. Absent: a state of an older bigjson, in
 * which each file has a filter of its own.
 */
wanted?: SessionWanted, };

/**
 * Search and filter of all open files.
 */
export type SessionWanted = { search?: string, 
/**
 * Where it looks, as `in` of a `StageFilter`. Only with a search.
 */
searchIn?: SearchIn, filter?: string, };

/**
 * How a file is shown in its folder, by the system on which bigjson runs.
 */
export type ShowsFile = "finder" | "explorer" | "folder";

/**
 * A stage. In a list of stages a parent stands before its children.
 */
export type Stage = { id: StageId, 
/**
 * Absent: it lies directly in the container.
 */
parent?: StageId, 
/**
 * Absent when the user gave none.
 */
name?: string, text: string, 
/**
 * As in `StageFilter`.
 */
rest?: boolean, };

/**
 * - `add`: a new stage. When the parent has one with the same `text` and `rest`
 *   already, nothing changes, and the answer names that one.
 * - `edit`: another filter for a stage, and for its rest, or for the stage whose rest
 *   it is.
 * - `rename`: without `name` it is shown by its filter again.
 * - `delete`: the stage and all below it.
 */
export type StageChange = { "kind": "add", parent?: StageId, text: string, rest?: boolean, } | { "kind": "edit", stage: StageId, text: string, } | { "kind": "rename", stage: StageId, name?: string, } | { "kind": "delete", stage: StageId, };

/**
 * A link of a chain: the search of the page, or the filter of a stage.
 */
export type StageFilter = { text: string, 
/**
 * The records for which `text` is not true, broken ones included. Absent means no.
 */
rest?: boolean, 
/**
 * `text` is no condition but the search of the page: it is looked for in the whole record,
 * in an object also in its key, in any letter case. Absent means no.
 */
search?: boolean, 
/**
 * Only with `search`: the one value in which it looks. Absent: the whole record, in an
 * object also its key.
 */
in?: SearchIn, };

/**
 * The number of a stage in the tree of its container, from 1, given by the server.
 */
export type StageId = number;

/**
 * The answer to `stages.get` and `stages.change`: the whole tree as it is now.
 */
export type StagesAnswer = { 
/**
 * The stage that was added, or was there already. Only after `add`.
 */
stage?: StageId, stages: Array<Stage>, };

/**
 * `stages.change`: one step on the tree of a container, so that two tabs do not
 * overwrite each other's.
 */
export type StagesChange = { file: FileId, container: ContainerPath, change: StageChange, };

/**
 * `stages.get`: the tree of a container.
 */
export type StagesGet = { file: FileId, container: ContainerPath, };

/**
 * `stages.text`: a chain as one condition with the same records.
 */
export type StagesText = { 
/**
 * From the top.
 */
within: Array<StageFilter>, };

/**
 * The answer to `stages.text`.
 */
export type StagesTextAnswer = { text: string, };

/**
 * `stages.updated`: another tab has changed the tree of a container.
 */
export type StagesUpdated = { file: FileId, container: ContainerPath, stages: Array<Stage>, };

/**
 * `storage.clear`.
 */
export type StorageClear = { what: StorageKind, };

/**
 * The answer to `storage.clear`.
 */
export type StorageClearAnswer = { 
/**
 * Bytes.
 */
freed: number, };

/**
 * `storage.get`: what bigjson keeps on the disk.
 */
export type StorageGet = Record<symbol, never>;

/**
 * The answer to `storage.get`. Sizes are in bytes.
 */
export type StorageGetAnswer = { 
/**
 * The folder of the sessions, as a full path.
 */
folder: string, 
/**
 * The index cache of files that were opened without a session.
 */
cache: number, 
/**
 * Copies of dropped files and of data from a pipe, outside of sessions.
 */
copies: number, sessions: Array<SessionStorage>, 
/**
 * All indexes on fields together, and the most that they may take.
 */
fieldIndexes: number, fieldIndexesMax: number, 
/**
 * What `unused` of `storage.clear` would free.
 */
unused: number, };

/**
 * - `cache`: the index cache.
 * - `copies`: the copies that no open file uses, outside of sessions.
 * - `unused`: the indexes of sessions that were not opened for 30 days, and those of
 *   files that are no longer in their session.
 */
export type StorageKind = "cache" | "copies" | "unused";

/**
 * A closed stand-in for a large value.
 */
export type Stub = { 
/**
 * From the record, also in the outline of a value inside it.
 */
path: ValuePath, kind: StubKind, bytes: number, 
/**
 * The number of items or members. `null` for a text value.
 */
children: number | null, };

export type StubKind = "array" | "object" | "string";

/**
 * A suggested condition.
 */
export type Suggestion = { group: SuggestionGroup, 
/**
 * The condition.
 */
text: string, 
/**
 * The estimated share of records that match.
 */
share: number, 
/**
 * The `path` of the field it is about. `null` when it is about whole records.
 */
field: string | null, };

/**
 * The heading of a suggestion, in the order of display: "Values", "Missing
 * fields", "Type outliers", "Format outliers", "Numbers", "Nulls and empties",
 * "Broken lines", "Large records".
 */
export type SuggestionGroup = "values" | "missing" | "types" | "formats" | "numbers" | "empties" | "broken" | "large";

/**
 * `tally.close`.
 */
export type TallyClose = { tally: TallyId, };

/**
 * `tally.counts`: files of a tally whose count is new. The others stay as they were told.
 */
export type TallyCounts = { tally: TallyId, counts: Array<FileCount>, 
/**
 * Every file is counted, or cannot be. When a file changes, more follows.
 */
done: boolean, };

/**
 * A file of a tally.
 */
export type TallyFile = { file: FileId, 
/**
 * In a schema check: the schema of this file, in place of the one in `spec`. Absent there:
 * it is inferred from the file.
 */
schema?: string, };

/**
 * The number of a tally, given by the server.
 */
export type TallyId = number;

/**
 * `tally.open`: counts the records of whole files that a spec lists, of a file that is one object
 * its keys. A tab has one tally: a new one ends the one before.
 */
export type TallyOpen = { 
/**
 * In the order in which they are counted.
 */
files: Array<TallyFile>, spec: ViewSpec, };

/**
 * The answer to `tally.open`.
 */
export type TallyOpenAnswer = { tally: TallyId, };

/**
 * A part of the text of a filter or a query, in UTF-16 units from 0, as JavaScript counts.
 */
export type TextRange = { start: number, 
/**
 * After the last unit. Equal to `start` when something is missing at the
 * end.
 */
end: number, };

export type Theme = "dark" | "light";

/**
 * A piece of the text of a filter or a query, for colouring.
 */
export type Token = { start: number, 
/**
 * After the last character.
 */
end: number, type: TokenKind, };

/**
 * The names are those of the preview's lexer and of its `t-…` style classes.
 *
 * - `field`: a name in a path; `dot`: the `.` of a path; `meta`: a `$` name.
 * - `func`: the name of a function; `kind`: a type or format after `is`.
 * - `keyword`: a word such as `and`, `in` or `contains`; also `&&`, `||`, `!`.
 * - `op`: a comparison or a sign of arithmetic; `punct`: brackets, commas, and
 *   the `*` of `[*]`.
 * - `name`: the name of a value in a query, such as `r`; `comment`: a comment there.
 * - `error`: text that is no token.
 */
export type TokenKind = "field" | "dot" | "meta" | "func" | "keyword" | "kind" | "string" | "number" | "date" | "regex" | "bool" | "null" | "op" | "punct" | "name" | "comment" | "error";

/**
 * A type with its share of the field's values.
 */
export type TypeShare = { type: ValueType, share: number, };

/**
 * The way from a record down to a value inside it. Empty for the whole record.
 * In an object container the record is the member's value.
 */
export type ValuePath = Array<PathStep>;

/**
 * A value with the share of records that have it.
 */
export type ValueShare = { 
/**
 * The value as JSON text, ready for a condition.
 */
value: string, share: number, };

/**
 * A type of a value, named as after `is` in Conditions. `integer` is used when
 * all numbers seen were whole, otherwise all of them count as `number`.
 */
export type ValueType = "string" | "number" | "integer" | "boolean" | "null" | "array" | "object";

/**
 * An open view.
 */
export type View = { id: ViewId, kind: ViewKind, 
/**
 * The number of records in the container, whatever the spec, without
 * pending changes. `null` until the container is indexed.
 */
records: number | null, 
/**
 * The offset in the file of the container's first byte.
 */
start: number, 
/**
 * The offset after the container's last byte. `null` until the index has found
 * it; until then the scrollbar uses the size of the file.
 */
end: number | null, 
/**
 * The texts to mark in the records, in the order of the condition. Absent
 * when there are none.
 */
highlights?: Array<Highlight>, 
/**
 * Fields that the filter reads, that have no index and could have one: the
 * first few, as in the field list. Absent when there are none.
 */
unindexed?: Array<string>, };

/**
 * `view.close`: closes a view and stops its work. Phase 1.
 */
export type ViewClose = { view: ViewId, };

/**
 * `view.count`: how many records match, as far as counted. Phase 2; `kinds`
 * from phase 4, `fromIndex` from phase 2x.
 */
export type ViewCount = { view: ViewId, matched: number, 
/**
 * The records tested so far.
 */
checked: number, 
/**
 * The records in the container. `null` until known.
 */
total: number | null, 
/**
 * The part of the container's bytes that is done, from 0 to 1.
 */
share: number, done: boolean, 
/**
 * The count was stopped with `cancel`. Absent means no.
 */
cancelled?: boolean, 
/**
 * The records that were too large to test.
 */
skipped: number, 
/**
 * The matches that are broken records.
 */
broken: number, 
/**
 * The time spent, in milliseconds.
 */
elapsed: number, 
/**
 * The matches in each of the equal parts of the container's bytes.
 */
ticks: Array<number>, 
/**
 * The records with each kind of violation, most frequent first. Only in a
 * schema check.
 */
kinds?: Array<KindCount>, 
/**
 * The part of the container's bytes that indexes on fields answered, from 0 to
 * 1. Absent when it is 0.
 */
fromIndex?: number, };

/**
 * `view.hint`: says where the tab looks now. Phase 1.
 */
export type ViewHint = { view: ViewId, 
/**
 * The record at the top of the screen. `null` when no record is listed.
 */
anchor: RecordId | null, 
/**
 * The records folded by hand: their ids are translated at the next Save.
 * A list replaces the earlier one. Absent: the earlier list stays.
 */
keep?: Array<RecordId>, 
/**
 * The page got the focus, so the server checks the file. Absent means no.
 */
focus?: boolean, };

/**
 * The number of a view, given by the server.
 */
export type ViewId = number;

/**
 * What a container holds: `list` for lines or the items of an array, `object`
 * for the members of an object.
 */
export type ViewKind = "list" | "object";

/**
 * `view.open`: shows a container with a spec. Opening a view is what "applying
 * the filter" means. Phase 1; filters from phase 2, schema checks from phase 4.
 */
export type ViewOpen = { file: FileId, container: ContainerPath, 
/**
 * `null` shows every record.
 */
spec: ViewSpec | null, };

/**
 * The answer to `view.open`.
 */
export type ViewOpenAnswer = { view: View, };

/**
 * A record in a window.
 */
export type ViewRecord = { id: RecordId, 
/**
 * The offset of the record in the file as it was opened. For an inserted
 * record: that of the record it follows, and 0 at the start. The scrollbar
 * uses it: the thumb is at (`at` - `start`) / (`end` - `start`) of the view.
 * So the UI never reads a number out of an id.
 */
at: number, 
/**
 * The exact record number, from 1. `null` when it is not known yet, and for
 * an inserted record.
 */
number: number | null, 
/**
 * An estimated number. Absent when `number` is known, and for an inserted
 * record.
 */
estimate?: number, 
/**
 * The member's name, unescaped. Only in an object container.
 */
key?: string, 
/**
 * The size of the record's text; of the value, for a member. `null` when its
 * end is not known yet: in `{"orders":[ … ]}` the member `orders` is on
 * screen, and can be zoomed into, while the index is still inside it.
 */
bytes: number | null, 
/**
 * `null` when it is not checked yet.
 */
valid: boolean | null, 
/**
 * Why the record is broken, or its first schema violation.
 */
reason?: string, 
/**
 * The first violations, in a schema check. Absent when there are none.
 */
violations?: Array<Violation>, 
/**
 * Absent when no pending change touches the record.
 */
state?: RecordState, 
/**
 * The record no longer matches but is still listed. Absent means no.
 */
kept?: boolean, 
/**
 * The values that were changed. Absent when there are none.
 */
changed?: Array<ValuePath>, 
/**
 * The kinds of its violations, such as `user.email · format`, in a schema
 * check. Absent when there are none.
 */
kinds?: Array<string>, 
/**
 * The one-line text, or the whole text when it was asked for with `whole`.
 */
text: string, 
/**
 * The text was cut. Absent means no.
 */
cut?: boolean, };

/**
 * `view.records`: the next records of a window whose answer had the end
 * `pending`. They continue where the last answer stopped. Phase 1.
 */
export type ViewRecords = { view: ViewId, 
/**
 * The `id` of the `view.window`.
 */
re: number, 
/**
 * In file order, also when `dir` was -1.
 */
records: Array<ViewRecord>, 
/**
 * `pending`: still more events follow.
 */
end: WindowEnd | null, 
/**
 * How many records were tested for this window, in all.
 */
checked: number, 
/**
 * The change state of the file that the records show.
 */
rev: number, 
/**
 * The syntax error that ended the container. There exactly when `end` is
 * `end`, `dir` is 1 and such an error is the reason, also without records.
 */
syntaxError?: DocumentError, };

/**
 * What a view shows.
 *
 * - `filter`: the records for which the condition in `text` is true. Phase 2.
 * - `schema`: the records that break, or fit, the JSON Schema whose text is in
 *   `schema`. Phase 4. `kind` narrows them to one kind of violation, written as
 *   in `kinds` of a record.
 */
export type ViewSpec = { "mode": "filter", text: string, 
/**
 * The chain above `text`, from the top: the search and the stages. Only their
 * records are tested. `text` may be empty then. Absent: all records are.
 */
within?: Array<StageFilter>, } | { "mode": "schema", schema: string, show: SchemaShow, kind?: string, 
/**
 * The chain, as for a filter: only its records are checked. Absent: all records
 * are.
 */
within?: Array<StageFilter>, };

/**
 * `view.window`: the next visible records from a place. Phase 1.
 */
export type ViewWindow = { view: ViewId, from: WindowFrom, dir: Direction, 
/**
 * The most records to send; at most `windowRecords` of the limits.
 */
count: number, 
/**
 * The record named by `from` may be in the answer.
 */
inclusive: boolean, 
/**
 * Send whole texts instead of one-line texts, for records up to `openWhole`
 * of the limits.
 */
whole?: boolean, };

/**
 * The answer to `view.window`.
 */
export type ViewWindowAnswer = { 
/**
 * The change state of the file that the records show.
 */
rev: number, 
/**
 * In file order, also when `dir` is -1.
 */
records: Array<ViewRecord>, 
/**
 * `null`: there may be more records that way.
 */
end: WindowEnd | null, 
/**
 * How many records were tested for this window.
 */
checked: number, 
/**
 * The syntax error that ended the container. There exactly when `end` is
 * `end`, `dir` is 1 and such an error is the reason, also without records.
 */
syntaxError?: DocumentError, };

/**
 * One way in which a record breaks the schema.
 */
export type Violation = { 
/**
 * The value at fault; for a missing member, the object around it.
 */
path: ValuePath, message: string, };

/**
 * Why a window ends: with `end` there is nothing further that way, with
 * `pending` the rest follows as `view.records`.
 */
export type WindowEnd = "end" | "pending";

/**
 * Where a window starts.
 *
 * - `id`: at this record.
 * - `fraction`: at this share of the container's bytes, from 0 to 1.
 * - `number`: at the record with this number, from 1. Waits for the index.
 */
export type WindowFrom = { "id": RecordId } | { "fraction": number } | { "number": number };
