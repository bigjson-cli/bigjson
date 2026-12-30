// The texts of the page. They come from the catalogue: `texts/`, written by `cargo texts`.
declare const isText: unique symbol;

/** A text for the user. Only `texts/` makes one out of words. */
export type Text = string & { readonly [isText]: true };

/** For the files in `texts/` alone. */
export const made = (words: string): Text => words as Text;

/** A name, a path or a value of the user's own. Never words of bigjson. */
export const data = (value: string): Text => value as Text;

/** Texts behind each other, with a sign between them that is no word. */
export const joined = (parts: readonly Text[], sign: '' | ' · ' | ', '): Text => parts.join(sign) as Text;

/** A sentence that the server has sent: it comes from the same catalogue. */
export const told = (message: string): Text => message as Text;
