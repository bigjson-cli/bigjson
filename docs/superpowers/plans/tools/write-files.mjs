#!/usr/bin/env node
// Writes the files that a plan carries, exactly as the plan has them.
import { lstatSync, mkdirSync, readFileSync, realpathSync, statSync, writeFileSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, posix, relative, sep, win32 } from 'node:path';

const usage = 'usage: write-files.mjs <plan.md> [--task <n>] [--step <m>] [--out <dir>] [--list]';
let planName = 'write-files';

class Refusal extends Error {}
function refuse(line, message) {
  throw new Refusal(`${planName}:${line}: ${message}`);
}

function readArguments(args) {
  const options = {};
  let plan;
  let wrong;
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (['--task', '--step', '--out', '--list'].includes(arg)) {
      const name = arg.slice(2);
      if (name in options) wrong ??= `${arg} is given twice`;
      if (name === 'list') options.list = true;
      else if (args[i + 1] === undefined || args[i + 1].startsWith('--')) wrong ??= `${arg} needs a value`;
      else options[name] = args[(i += 1)];
    } else if (plan === undefined && !arg.startsWith('-')) plan = arg;
    else wrong ??= `unknown option: ${arg}`;
  }
  if (plan !== undefined) planName = basename(plan);
  if (wrong) refuse(1, wrong);
  if (plan === undefined) refuse(1, usage);
  if (options.step !== undefined && options.task === undefined) refuse(1, '--step needs --task');
  return { plan, ...options };
}

// Returns the tasks with their steps, and every file block with its place.
function parse(text) {
  const tasks = [];
  const blocks = [];
  let fence = null; // the open fence
  let marker = null; // the File line that waits for its fence
  let task = null;
  let step = null;

  text.replace(/^\uFEFF/, '').split(/\r?\n/).forEach((line, i) => {
    const number = i + 1;
    if (fence) {
      if (fence.end.test(line)) fence = null;
      else fence.lines?.push(line);
      return;
    }
    const open = /^( *)(`{3,}(?=[^`]*$)|~{3,})/.exec(line);
    if (marker) {
      if (line.trim() === '') return;
      if (!open || open[1] !== '') refuse(marker.line, 'no code block after the File line');
    }
    if (open) {
      const [, indent, ticks] = open;
      // Closed by the same character, at least as many times, with nothing after.
      const end = new RegExp(`^ {0,${indent.length + 3}}${ticks[0]}{${ticks.length},}[ \\t]*$`);
      fence = { end, number, lines: marker ? [] : null };
      if (marker) blocks.push({ ...marker, lines: fence.lines });
      marker = null;
      return;
    }
    const heading = /^(#{1,6})[ \t]+(.*)$/.exec(line);
    if (heading) {
      step = null;
      const level = heading[1].length;
      if (level === 2 || level === 3) {
        const found = level === 3 && /^Task (\d+):(.*)$/.exec(heading[2]);
        task = found ? { number: found[1], title: found[2].trim(), line: number, steps: [] } : null;
        if (task) tasks.push(task);
      }
      return;
    }
    const stepLine = /^- \[[ xX]\] \*\*Step (\d+):(.*)$/.exec(line);
    if (stepLine) {
      step = task && { number: stepLine[1], title: stepLine[2].replace('**', '').trim(), line: number };
      task?.steps.push(step);
      return;
    }
    if (/^\s*\*\*File:/.test(line)) {
      const file = /^\*\*File: `([^`]+)`\*\*\s*$/.exec(line);
      if (!file) refuse(number, 'this File line is not of the form **File: `path`**');
      marker = { path: file[1], line: number, task, step };
    }
  });

  if (marker) refuse(marker.line, 'no code block after the File line');
  if (fence) refuse(fence.number, 'the code block is not closed');
  return { tasks, blocks };
}

// The one task or step with this number.
function only(list, number, name, missing) {
  const found = list.filter((entry) => entry.number === number);
  if (found.length > 1) refuse(found[1].line, `${name} occurs a second time`);
  if (found.length === 0) refuse(...missing);
  return found[0];
}

function checkPath(block) {
  const path = posix.normalize(block.path);
  if (isAbsolute(block.path) || win32.isAbsolute(block.path)) refuse(block.line, `the path is absolute: ${block.path}`);
  if (path === '..' || path.startsWith('../')) refuse(block.line, `the path leaves the output folder: ${path}`);
  if (path === '.' || path.endsWith('/') || path.includes('\0')) refuse(block.line, `the path does not name a file: ${path}`);
  return path;
}

const look = (path) => {
  try {
    return lstatSync(path);
  } catch (error) {
    if (error.code === 'ENOENT') return null;
    throw error;
  }
};

// Looks at what is on disk already, so that no write fails half way or goes
// through a link to a place outside the output folder.
function checkTarget(outDir, path, line) {
  const parts = path.split('/');
  for (let i = 0; i < parts.length; i += 1) {
    const prefix = parts.slice(0, i + 1).join('/');
    const at = join(outDir, prefix);
    let entry = look(at);
    if (!entry) return;
    if (entry.isSymbolicLink()) {
      let to;
      try {
        to = relative(realpathSync(outDir), realpathSync(at));
      } catch {
        refuse(line, `the path goes through a broken link: ${path}`);
      }
      if (to === '..' || to.startsWith(`..${sep}`) || isAbsolute(to)) refuse(line, `the path leaves the output folder: ${path}`);
      entry = statSync(at);
    }
    const last = i === parts.length - 1;
    if (last && entry.isDirectory()) refuse(line, `a folder is in the place of the file: ${path}`);
    if (!last && !entry.isDirectory()) refuse(line, `a file is in the place of a folder: ${prefix}`);
  }
}

function printList(tasks, blocks) {
  for (const task of tasks) {
    console.log(`Task ${task.number}: ${task.title}`);
    for (const step of task.steps) {
      console.log(`  Step ${step.number}: ${step.title}`);
      for (const block of blocks) if (block.step === step) console.log(`    ${checkPath(block)}`);
    }
  }
  const outside = blocks.filter((block) => !block.step);
  if (outside.length > 0) console.log('Outside any step:');
  for (const block of outside) console.log(`  ${checkPath(block)} (line ${block.line})`);
}

function main(args) {
  const options = readArguments(args);
  let text;
  try {
    text = readFileSync(options.plan, 'utf8');
  } catch (error) {
    refuse(1, `cannot read the plan: ${error.code}`);
  }
  let { tasks, blocks } = parse(text);

  let task;
  let step;
  if (options.task !== undefined) {
    task = only(tasks, options.task, `Task ${options.task}`, [1, `the plan has no Task ${options.task}`]);
    tasks = [task];
    blocks = blocks.filter((block) => block.task === task);
  }
  if (options.step !== undefined) {
    const name = `Task ${task.number}, step ${options.step}`;
    step = only(task.steps, options.step, name, [task.line, `Task ${task.number} has no step ${options.step}`]);
    tasks = [{ ...task, steps: [step] }];
    blocks = blocks.filter((block) => block.step === step);
  }
  if (options.list) return printList(tasks, blocks);

  if (blocks.length === 0) {
    if (step) refuse(step.line, `Task ${task.number}, step ${step.number} writes no file`);
    if (task) refuse(task.line, `Task ${task.number} writes no file`);
    refuse(1, 'the plan writes no file');
  }

  // Everything is checked before the first write.
  const outDir = options.out ?? '.';
  const files = new Map(blocks.map((block) => [checkPath(block), block]));
  if (look(outDir) && !statSync(outDir).isDirectory()) refuse(1, `the output folder is not a folder: ${outDir}`);
  for (const [path, block] of files) {
    for (let folder = posix.dirname(path); folder !== '.'; folder = posix.dirname(folder)) {
      if (files.has(folder)) refuse(block.line, `${folder} is a file of the plan and a folder of ${path}`);
    }
    checkTarget(outDir, path, block.line);
  }

  for (const [path, block] of files) {
    mkdirSync(dirname(join(outDir, path)), { recursive: true });
    writeFileSync(join(outDir, path), `${block.lines.join('\n')}\n`);
    console.log(`wrote ${path} (${block.lines.length} lines)`);
  }
  console.log(`${files.size} files`);
}

try {
  main(process.argv.slice(2));
} catch (error) {
  console.error(error instanceof Refusal ? error.message : `${planName}: ${error.message}`);
  process.exitCode = 2;
}
