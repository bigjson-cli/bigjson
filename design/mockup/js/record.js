// One record as the rest of the preview sees it: a parsed value plus lazily
// built raw text. Counting visits millions of records and rarely needs the
// text, so it is only stringified on demand.

/** Size of a string in UTF-8 bytes, without encoding it. */
export function utf8Length(text) {
  let bytes = text.length;
  for (let i = 0; i < text.length; i++) {
    const code = text.charCodeAt(i);
    if (code > 0x7ff) bytes += code >= 0xd800 && code <= 0xdfff ? 1 : 2;
    else if (code > 0x7f) bytes += 1;
  }
  return bytes;
}

export class Rec {
  #text;

  /**
   * @param value  parsed value (undefined for a broken line)
   * @param extra  { valid, text, key, lazy }; `lazy` marks a member too big to
   *               hold as a value: { count, childKey }
   */
  constructor(value, extra = {}) {
    this.value = value;
    this.valid = extra.valid ?? true;
    this.key = extra.key;
    this.lazy = extra.lazy;
    this.#text = extra.text;
    this.state = null; // null | 'modified' | 'added' | 'deleted'
    this.changedPaths = null; // paths touched by pending changes
  }

  get text() {
    return (this.#text ??= JSON.stringify(this.value));
  }
}

/** The `$line`, `$bytes`, `$valid` and `$raw` side of a record. */
export class Meta {
  #rec;

  constructor(rec, id) {
    this.#rec = rec;
    this.line = Math.floor(id) + 1;
  }
  get valid() {
    return this.#rec.valid;
  }
  get raw() {
    return this.#rec.text;
  }
  get bytes() {
    return utf8Length(this.#rec.text);
  }
}
