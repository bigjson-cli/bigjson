// Written from crates/bigjson-text/texts/. Do not edit.
// To write it again: cargo texts

"use strict";

// error: bigjson: cannot start the program: {reason:system}
exports.cannotStart = (reason) => `bigjson: cannot start the program: ${reason}`;

// error: If yours is one of them, install again without --omit=optional.
exports.installAgain = () => `If yours is one of them, install again without --omit=optional.`;

// error: bigjson: there is no program for this system ({system}).
exports.noProgram = (system) => `bigjson: there is no program for this system (${system}).`;

// error: If it is not, please report it at {link}
exports.reportIt = (link) => `If it is not, please report it at ${link}`;

// error: Supported: {systems}.
exports.supported = (systems) => `Supported: ${systems}.`;
