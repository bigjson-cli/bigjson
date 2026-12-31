#!/usr/bin/env node
// The command `bigjson` of the npm package. It finds the package with the
// program of this system and runs it with the same arguments, input and output.
// Node 18 or later, no dependency.

"use strict";

const { spawn } = require("node:child_process");
const { closeSync, openSync } = require("node:fs");
const { constants } = require("node:os");
const path = require("node:path");
const texts = require("./texts.js");

const ISSUES = "https://github.com/bigjson-cli/bigjson/issues";

function fail(message) {
	process.stderr.write(`${message}\n`);
	process.exit(1);
}

// The path of the program. The names of the platform packages are those of
// `optionalDependencies`; each ends in `/<platform>-<cpu>`.
function program() {
	const names = Object.keys(require("../package.json").optionalDependencies);
	const own = `${process.platform}-${process.arch}`;
	const name = names.find((entry) => entry.endsWith(`/${own}`));
	if (name !== undefined) {
		try {
			const folder = path.dirname(require.resolve(`${name}/package.json`));
			return path.join(folder, process.platform === "win32" ? "bigjson.exe" : "bigjson");
		} catch (error) {
			if (error.code !== "MODULE_NOT_FOUND") {
				throw error;
			}
		}
	}
	const platforms = names.map((entry) => entry.slice(entry.lastIndexOf("/") + 1)).join(", ");
	return fail(
		[
			texts.noProgram(own),
			texts.supported(platforms),
			texts.installAgain(),
			texts.reportIt(ISSUES),
		].join("\n"),
	);
}

// Whether this process has a terminal that could send it Ctrl+C. The standard
// streams do not tell: all three can be redirected at a terminal.
function atTerminal() {
	try {
		closeSync(openSync("/dev/tty"));
		return true;
	} catch {
		return false;
	}
}

const file = program();

// The launcher stays until the program has ended, and passes signals on.
// Ctrl+C is different: the terminal sends it to the program too, and a second
// interrupt would mean "quit although there are unsaved changes". So SIGINT is
// passed on only without a terminal, and so is SIGQUIT, which is Ctrl+\ there.
// On Windows, which has no SIGQUIT, `kill` ends a process at once, so nothing is
// passed on there.
const fromTerminal = ["SIGINT", "SIGQUIT"];
const passedOn = ["SIGINT", "SIGTERM", "SIGHUP", "SIGQUIT"].filter((name) => name in constants.signals);
const listeners = passedOn.map((signal) => {
	const listener = () => {
		if (process.platform !== "win32" && !(fromTerminal.includes(signal) && atTerminal())) {
			child.kill(signal);
		}
	};
	process.on(signal, listener);
	return [signal, listener];
});

// After the listeners: a signal that came between the two would end the launcher alone, and
// the program would go on without it. A listener is called when this script has run, so the
// child is there.
const child = spawn(file, process.argv.slice(2), { stdio: "inherit" });

child.on("error", (error) => fail(texts.cannotStart(error.message)));

child.on("exit", (code, signal) => {
	for (const [name, listener] of listeners) {
		process.removeListener(name, listener);
	}
	if (signal === null) {
		process.exitCode = code;
		return;
	}
	// End as the program did. The exit code is for a signal that does not end us.
	process.exitCode = 128 + (constants.signals[signal] ?? 0);
	process.kill(process.pid, signal);
});
