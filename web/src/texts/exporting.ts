// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

import { formatCount, plural } from '../format.ts';
import { made, type Text } from '../text.ts';

/** error: {sentence}. Add --overwrite to replace it. */
export const addOverwrite = (sentence: string): Text => made(`${sentence}. Add --overwrite to replace it.`);

/** error: {message} (line {line:plain}, column {column:plain}) */
export const atPlace = (column: number, line: number, message: string): Text => made(`${message} (line ${line}, column ${column})`);

/** hint: The columns are the fields of a sample. Name them with --query to be sure. */
export const columnsSampled: Text = /* @__PURE__ */ made(`The columns are the fields of a sample. Name them with --query to be sure.`);

/** warning: The document is broken at offset {offset:number}: {reason:text}. What follows there is missing. */
export const documentBroken = (offset: number, reason: Text): Text => made(`The document is broken at offset ${formatCount(offset)}: ${reason}. What follows there is missing.`);

/** error: The download cannot be offered: {reason:system} */
export const downloadNotOffered = (reason: string): Text => made(`The download cannot be offered: ${reason}`);

/** error: The download cannot be written: {error:system} */
export const downloadNotWritten = (error: string): Text => made(`The download cannot be written: ${error}`);

/** part: download */
export const fileName: Text = /* @__PURE__ */ made(`download`);

/** reason: its folder is a link */
export const folderIsLink: Text = /* @__PURE__ */ made(`its folder is a link`);

/** error: --in: {name} has a record on each line. Only a JSON document has lists inside. */
export const inLines = (name: string): Text => made(`--in: ${name} has a record on each line. Only a JSON document has lists inside.`);

/** error: --in: name the list by the way to it, such as orders, data.orders or ."odd name" */
export const inName: Text = /* @__PURE__ */ made(`--in: name the list by the way to it, such as orders, data.orders or ."odd name"`);

/** error: --in: {given} leads to no list and no object in {name} */
export const inNothing = (given: string, name: string): Text => made(`--in: ${given} leads to no list and no object in ${name}`);

/** part: {count:number} broken record | {count:number} broken records */
export const leftBroken = (count: number): Text => count === 1 ? made(`${formatCount(count)} broken record`) : made(`${formatCount(count)} broken records`);

/** part: {count:record} that is too large or took too much work | {count:record} that are too large or took too much work */
export const leftLarge = (count: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} that is too large or took too much work`) : made(`${plural(count, 'record', 'records')} that are too large or took too much work`);

/** part: {count:record} that is too large or took too much work: it is record {first:number} | {count:record} that are too large or took too much work: the first is record {first:number} */
export const leftLargeFrom = (count: number, first: number): Text => count === 1 ? made(`${plural(count, 'record', 'records')} that is too large or took too much work: it is record ${formatCount(first)}`) : made(`${plural(count, 'record', 'records')} that are too large or took too much work: the first is record ${formatCount(first)}`);

/** label: {name}.changes.json */
export const nameChanges = (name: string): Text => made(`${name}.changes.json`);

/** label: {stem}.export.{extension} */
export const nameExport = (extension: string, stem: string): Text => made(`${stem}.export.${extension}`);

/** label: {stem}.filtered.{extension} */
export const nameFiltered = (extension: string, stem: string): Text => made(`${stem}.filtered.${extension}`);

/** reason: its name is taken */
export const nameTaken: Text = /* @__PURE__ */ made(`its name is taken`);

/** error: There is not enough space for the download */
export const noSpaceForDownload: Text = /* @__PURE__ */ made(`There is not enough space for the download`);

/** reason: the file is not in its folder */
export const notInFolder: Text = /* @__PURE__ */ made(`the file is not in its folder`);

/** error: {option}: {name} is not UTF-8 text */
export const notUtf8File = (name: string, option: string): Text => made(`${option}: ${name} is not UTF-8 text`);

/** error: {option}: {problem:text} */
export const ofOption = (option: string, problem: Text): Text => made(`${option}: ${problem}`);

/** error: --out does not take -. Leave out --out to write to standard output, or give ./- for a file with the name -. */
export const outDash: Text = /* @__PURE__ */ made(`--out does not take -. Leave out --out to write to standard output, or give ./- for a file with the name -.`);

/** error: {name} is the file that is read. Choose another name. */
export const outIsInput = (name: string): Text => made(`${name} is the file that is read. Choose another name.`);

/** error: {name} leads to a file that has no name any more, so it cannot be replaced */
export const outNameless = (name: string): Text => made(`${name} leads to a file that has no name any more, so it cannot be replaced`);

/** error: {name} leads to a file that has no name any more, so it cannot be replaced. To write to standard output, leave --out away. */
export const outNamelessStdout = (name: string): Text => made(`${name} leads to a file that has no name any more, so it cannot be replaced. To write to standard output, leave --out away.`);

/** error: {name} is not a regular file, so it cannot be replaced */
export const outNotRegular = (name: string): Text => made(`${name} is not a regular file, so it cannot be replaced`);

/** error: {name} is not a regular file, so it cannot be replaced. To write to standard output, leave --out away. */
export const outNotRegularStdout = (name: string): Text => made(`${name} is not a regular file, so it cannot be replaced. To write to standard output, leave --out away.`);

/** status: Exporting {percent:plain}% */
export const progress = (percent: number): Text => made(`Exporting ${percent}%`);

/** part: standard output */
export const standardOutput: Text = /* @__PURE__ */ made(`standard output`);

/** error: Standard output goes to {name}, which is the file that is read. Choose another one. */
export const stdoutIsInput = (name: string): Text => made(`Standard output goes to ${name}, which is the file that is read. Choose another one.`);

/** reason: bigjson has stopped */
export const stopped: Text = /* @__PURE__ */ made(`bigjson has stopped`);

/** status: Stopped, but the new file is complete */
export const stoppedComplete: Text = /* @__PURE__ */ made(`Stopped, but the new file is complete`);

/** status: Stopped. Nothing was written. */
export const stoppedNothing: Text = /* @__PURE__ */ made(`Stopped. Nothing was written.`);

/** status: Stopped */
export const stoppedUnsaid: Text = /* @__PURE__ */ made(`Stopped`);

/** error: {option}: This query is too long */
export const tooLongQuery = (option: string): Text => made(`${option}: This query is too long`);

/** error: A record has changes at more than {limit:number} places, so it cannot be exported. Save the changes, then export. */
export const tooManyChanges = (limit: number): Text => made(`A record has changes at more than ${formatCount(limit)} places, so it cannot be exported. Save the changes, then export.`);

/** error: {max:number} downloads are waiting already. Try again in a minute. */
export const tooManyDownloads = (max: number): Text => made(`${formatCount(max)} downloads are waiting already. Try again in a minute.`);

/** error: {option}: {name} cannot be read: {error:system} */
export const unreadableFile = (error: string, name: string, option: string): Text => made(`${option}: ${name} cannot be read: ${error}`);

/** error: This value is too long */
export const valueTooLong: Text = /* @__PURE__ */ made(`This value is too long`);

/** notification: Exported {count:record} */
export const wrote = (count: number): Text => made(`Exported ${plural(count, 'record', 'records')}`);

/** notification: Exported {count:record}. Left out {left:text}. */
export const wroteLeftOut = (count: number, left: Text): Text => made(`Exported ${plural(count, 'record', 'records')}. Left out ${left}.`);

/** notification: Exported {count:record}. Left out {broken:text} and {large:text}. */
export const wroteLeftOutBoth = (broken: Text, count: number, large: Text): Text => made(`Exported ${plural(count, 'record', 'records')}. Left out ${broken} and ${large}.`);
