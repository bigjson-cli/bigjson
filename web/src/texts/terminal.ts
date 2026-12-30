// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** part: a link */
export const aLink: Text = /* @__PURE__ */ made(`a link`);

/** help: Open, filter, edit and export very large JSON and JSONL files in the browser */
export const about: Text = /* @__PURE__ */ made(`Open, filter, edit and export very large JSON and JSONL files in the browser`);

/** error: The address cannot be used: {error:system}. Choose another with --host or --port. */
export const addressUnusable = (error: string): Text => made(`The address cannot be used: ${error}. Choose another with --host or --port.`);

/** help: bigjson export writes records to a file or to standard output. See bigjson export --help. */
export const afterHelp: Text = /* @__PURE__ */ made(`bigjson export writes records to a file or to standard output. See bigjson export --help.`);

/** error: bigjson cannot clear the index cache and the copies: {error:system} */
export const cacheNotEmptied = (error: string): Text => made(`bigjson cannot clear the index cache and the copies: ${error}`);

/** error: bigjson cannot start: {error:system} */
export const cannotStart = (error: string): Text => made(`bigjson cannot start: ${error}`);

/** help: Write the records of a file, or what a query makes of them, without the browser */
export const exportAbout: Text = /* @__PURE__ */ made(`Write the records of a file, or what a query makes of them, without the browser`);

/** error: Something went wrong inside bigjson, at {place:text} */
export const faultAt = (place: Text): Text => made(`Something went wrong inside bigjson, at ${place}`);

/** reason: {path} is not a folder but a link or a file, so it is left as it is */
export const folderLeftAsIs = (path: string): Text => made(`${path} is not a folder but a link or a file, so it is left as it is`);

/** help: Clear the index cache first, and delete the copies of dropped files and piped data, and old downloads */
export const helpClearCache: Text = /* @__PURE__ */ made(`Clear the index cache first, and delete the copies of dropped files and piped data, and old downloads`);

/** help: Begin a table with the mark that Excel needs to read UTF-8 */
export const helpExcel: Text = /* @__PURE__ */ made(`Begin a table with the mark that Excel needs to read UTF-8`);

/** help: The file to read, or - for standard input. That is first copied to the disk, to its end, and the copy is deleted when the command ends. One line alone is read as a document: for a log, give --as jsonl */
export const helpFile: Text = /* @__PURE__ */ made(`The file to read, or - for standard input. That is first copied to the disk, to its end, and the copy is deleted when the command ends. One line alone is read as a document: for a log, give --as jsonl`);

/** help: Files to open. For a folder, the file dialog opens there */
export const helpFiles: Text = /* @__PURE__ */ made(`Files to open. For a folder, the file dialog opens there`);

/** help: Only the records that match this filter, written as in the filter of the page. One that begins with - is given as --filter=TEXT */
export const helpFilter: Text = /* @__PURE__ */ made(`Only the records that match this filter, written as in the filter of the page. One that begins with - is given as --filter=TEXT`);

/** help: Write this format. Without it, the ending of --out tells the format, and otherwise it is jsonl */
export const helpFormat: Text = /* @__PURE__ */ made(`Write this format. Without it, the ending of --out tells the format, and otherwise it is jsonl`);

/** help: Open the JSON and JSONL files in this folder. Can be given more than once */
export const helpFromDir: Text = /* @__PURE__ */ made(`Open the JSON and JSONL files in this folder. Can be given more than once`);

/** help: Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An item can also be {{"path": "a.log", "as": "jsonl"}}. Can be given more than once */
export const helpFromFile: Text = /* @__PURE__ */ made(`Open the files that this JSON file names: ["a.json", "logs/b.jsonl"]. Relative paths count from its folder. An item can also be {"path": "a.log", "as": "jsonl"}. Can be given more than once`);

/** help: Read piped data. It is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open */
export const helpFromPipe: Text = /* @__PURE__ */ made(`Read piped data. It is shown while it arrives, from a copy that is deleted when bigjson ends, unless a session is open`);

/** help: Bind this address instead of 127.0.0.1. Anyone on the network who has the link can then reach the files */
export const helpHost: Text = /* @__PURE__ */ made(`Bind this address instead of 127.0.0.1. Anyone on the network who has the link can then reach the files`);

/** help: Export this list inside a JSON document, not its top, such as data.orders */
export const helpIn: Text = /* @__PURE__ */ made(`Export this list inside a JSON document, not its top, such as data.orders`);

/** help: JSON or JSONL to show */
export const helpInputData: Text = /* @__PURE__ */ made(`JSON or JSONL to show`);

/** help: A list of files to open, one path on each line */
export const helpInputPaths: Text = /* @__PURE__ */ made(`A list of files to open, one path on each line`);

/** help: The same with a zero byte after each path, as from find -print0 */
export const helpInputPaths0: Text = /* @__PURE__ */ made(`The same with a zero byte after each path, as from find -print0`);

/** help: Read the file as this format */
export const helpKindOfFile: Text = /* @__PURE__ */ made(`Read the file as this format`);

/** help: Read the given files as this format */
export const helpKindOfFiles: Text = /* @__PURE__ */ made(`Read the given files as this format`);

/** help: What stands for a value that is not there: omit leaves it out, and any JSON is written in its place, such as null or '"-"' */
export const helpMissing: Text = /* @__PURE__ */ made(`What stands for a value that is not there: omit leaves it out, and any JSON is written in its place, such as null or '"-"'`);

/** help: Do not read or write the index cache */
export const helpNoCache: Text = /* @__PURE__ */ made(`Do not read or write the index cache`);

/** help: Do not put a ' before texts that begin with =, +, -, @ or a tab. Spreadsheets run such cells of a table as formulas */
export const helpNoGuard: Text = /* @__PURE__ */ made(`Do not put a ' before texts that begin with =, +, -, @ or a tab. Spreadsheets run such cells of a table as formulas`);

/** help: Do not open the browser */
export const helpNoOpen: Text = /* @__PURE__ */ made(`Do not open the browser`);

/** help: Write to this file instead of standard output */
export const helpOut: Text = /* @__PURE__ */ made(`Write to this file instead of standard output`);

/** help: Replace the file of --out if it exists */
export const helpOverwrite: Text = /* @__PURE__ */ made(`Replace the file of --out if it exists`);

/** help: Write what this query makes of the records, such as '$.filter(level == "error").map(r => r.id)'. Without a query they are written as they are */
export const helpQuery: Text = /* @__PURE__ */ made(`Write what this query makes of the records, such as '$.filter(level == "error").map(r => r.id)'. Without a query they are written as they are`);

/** help: Read the query from this file */
export const helpQueryFile: Text = /* @__PURE__ */ made(`Read the query from this file`);

/** help: Never write to your files. An export can only be downloaded */
export const helpReadOnly: Text = /* @__PURE__ */ made(`Never write to your files. An export can only be downloaded`);

/** help: With --from-dir: also the files in its subfolders, but not in hidden ones, in node_modules or behind links */
export const helpRecursive: Text = /* @__PURE__ */ made(`With --from-dir: also the files in its subfolders, but not in hidden ones, in node_modules or behind links`);

/** help: Limit file access to this folder. Can be given more than once */
export const helpRoot: Text = /* @__PURE__ */ made(`Limit file access to this folder. Can be given more than once`);

/** help: Open this session, or make it. It remembers the files, their filters, places and indexes. Files that are given too are added to it */
export const helpSession: Text = /* @__PURE__ */ made(`Open this session, or make it. It remembers the files, their filters, places and indexes. Files that are given too are added to it`);

/** help: Keep the sessions in this folder instead of your data folder */
export const helpSessionDir: Text = /* @__PURE__ */ made(`Keep the sessions in this folder instead of your data folder`);

/** help: List the sessions and exit */
export const helpSessions: Text = /* @__PURE__ */ made(`List the sessions and exit`);

/** help: Log to the terminal what bigjson does, never the content of records */
export const helpVerbose: Text = /* @__PURE__ */ made(`Log to the terminal what bigjson does, never the content of records`);

/** help: Open more than 100 files from --from-file, --from-dir and --from-pipe */
export const helpYes: Text = /* @__PURE__ */ made(`Open more than 100 files from --from-file, --from-dir and --from-pipe`);

/** status: Standard input is not open yet. It opens on the page by itself: lines as soon as they are known to be lines, a JSON document when all of it is here. */
export const inputNotOpenYet: Text = /* @__PURE__ */ made(`Standard input is not open yet. It opens on the page by itself: lines as soon as they are known to be lines, a JSON document when all of it is here.`);

/** error: Something went wrong inside bigjson. Try again. */
export const insideFault: Text = /* @__PURE__ */ made(`Something went wrong inside bigjson. Try again.`);

/** reason: a text that begins with - is joined to its option: {option}='…' */
export const joinedToOption = (option: string): Text => made(`a text that begins with - is joined to its option: ${option}='…'`);

/** warning: {path} is {kind:text}, so {effect:text} */
export const leftAlone = (effect: Text, kind: Text, path: string): Text => made(`${path} is ${kind}, so ${effect}`);

/** reason: it is not text */
export const messageNotText: Text = /* @__PURE__ */ made(`it is not text`);

/** error: The message cannot be read: {reason:system} */
export const messageUnreadable = (reason: string): Text => made(`The message cannot be read: ${reason}`);

/** reason: a value is required for '--missing <omit|JSON>' but none was supplied */
export const missingNone: Text = /* @__PURE__ */ made(`a value is required for '--missing <omit|JSON>' but none was supplied`);

/** reason: give omit or JSON, such as null */
export const missingWants: Text = /* @__PURE__ */ made(`give omit or JSON, such as null`);

/** status: {count:number} more problem. The terminal names them all. | {count:number} more problems. The terminal names them all. */
export const moreProblems = (count: number): Text => count === 1 ? made(`${formatCount(count)} more problem. The terminal names them all.`) : made(`${formatCount(count)} more problems. The terminal names them all.`);

/** status: {count:number} more problem at the start. The terminal names them all. | {count:number} more problems at the start. The terminal names them all. */
export const moreProblemsAtStart = (count: number): Text => count === 1 ? made(`${formatCount(count)} more problem at the start. The terminal names them all.`) : made(`${formatCount(count)} more problems at the start. The terminal names them all.`);

/** error: These are {count:file}. Add --yes to open more than {max:number} at once. */
export const needsYes = (count: number, max: number): Text => made(`These are ${plural(count, 'file', 'files')}. Add --yes to open more than ${formatCount(max)} at once.`);

/** part: nothing in it is used or deleted, and dropped files cannot be copied */
export const noCopies: Text = /* @__PURE__ */ made(`nothing in it is used or deleted, and dropped files cannot be copied`);

/** error: The current folder cannot be used: {error:system} */
export const noCurrentFolder = (error: string): Text => made(`The current folder cannot be used: ${error}`);

/** part: nothing in it is used or deleted, and exports cannot be downloaded */
export const noDownloads: Text = /* @__PURE__ */ made(`nothing in it is used or deleted, and exports cannot be downloaded`);

/** error: None of the files can be opened */
export const noFileOpened: Text = /* @__PURE__ */ made(`None of the files can be opened`);

/** error: No port from {first:plain} to {last:plain} is free. Choose another with --port. */
export const noFreePort = (first: number, last: number): Text => made(`No port from ${first} to ${last} is free. Choose another with --port.`);

/** error: Your home folder cannot be found */
export const noHomeFolder: Text = /* @__PURE__ */ made(`Your home folder cannot be found`);

/** error: This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again. */
export const noPage: Text = /* @__PURE__ */ made(`This bigjson was built without its page. Run "npm ci" and "npm run build" in web/, then build again.`);

/** error: The system gives no random numbers: {error:system} */
export const noRandom = (error: string): Text => made(`The system gives no random numbers: ${error}`);

/** error: Open the link that bigjson printed in the terminal */
export const noToken: Text = /* @__PURE__ */ made(`Open the link that bigjson printed in the terminal`);

/** part: not a folder */
export const notAFolder: Text = /* @__PURE__ */ made(`not a folder`);

/** part: --clear-cache does not clear it */
export const notEmptied: Text = /* @__PURE__ */ made(`--clear-cache does not clear it`);

/** error: This request does not come from the page of bigjson, so it is refused */
export const notFromPage: Text = /* @__PURE__ */ made(`This request does not come from the page of bigjson, so it is refused`);

/** error: This is not possible here */
export const notPossible: Text = /* @__PURE__ */ made(`This is not possible here`);

/** error: This version of bigjson cannot do this yet */
export const notYet: Text = /* @__PURE__ */ made(`This version of bigjson cannot do this yet`);

/** error: There is nothing here */
export const nothingHere: Text = /* @__PURE__ */ made(`There is nothing here`);

/** error: --from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe */
export const nothingPiped: Text = /* @__PURE__ */ made(`--from-pipe needs piped data, for example: kubectl logs web | bigjson --from-pipe`);

/** error: bigjson export - needs piped data, for example: kubectl logs web | bigjson export - --query '…' */
export const nothingPipedExport: Text = /* @__PURE__ */ made(`bigjson export - needs piped data, for example: kubectl logs web | bigjson export - --query '…'`);

/** hint: Open this link in your browser: {url} */
export const openTheLink = (url: string): Text => made(`Open this link in your browser: ${url}`);

/** warning: Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted */
export const openToNetwork: Text = /* @__PURE__ */ made(`Warning: anyone on the network who has the link can reach the files, and the connection is not encrypted`);

/** help: Use this port */
export const port: Text = /* @__PURE__ */ made(`Use this port`);

/** error: Port {port:plain} is in use. Choose another with --port. */
export const portInUse = (port: number): Text => made(`Port ${port} is in use. Choose another with --port.`);

/** hint: Press Ctrl+C to stop bigjson */
export const pressToStop: Text = /* @__PURE__ */ made(`Press Ctrl+C to stop bigjson`);

/** error: bigjson was started with --read-only, so your files cannot be changed */
export const readOnly: Text = /* @__PURE__ */ made(`bigjson was started with --read-only, so your files cannot be changed`);

/** reason: it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else */
export const secretDamaged: Text = /* @__PURE__ */ made(`it is damaged; if you delete it, bigjson makes a new one, and your sessions count as made by somebody else`);

/** error: The secret for your sessions, {path}, cannot be used: {reason:system} */
export const secretUnusable = (path: string, reason: string): Text => made(`The secret for your sessions, ${path}, cannot be used: ${reason}`);

/** error: bigjson has stopped */
export const serverStopped: Text = /* @__PURE__ */ made(`bigjson has stopped`);

/** error: These are more than {max:file}. That is the most that bigjson opens at once from a manifest, a folder or a list. */
export const tooManyFiles = (max: number): Text => made(`These are more than ${plural(max, 'file', 'files')}. That is the most that bigjson opens at once from a manifest, a folder or a list.`);

/** reason: "keep" has too many items */
export const tooManyKeptIds: Text = /* @__PURE__ */ made(`"keep" has too many items`);

/** part: an unknown place */
export const unknownPlace: Text = /* @__PURE__ */ made(`an unknown place`);
