/** The page as it stands, as HTML that needs no script. Runs in the browser. */
export function serialize(): string {
  const VOID = new Set(['br', 'hr', 'img', 'input', 'link', 'meta', 'wbr']);
  /** They say nothing about the look, or are written from the state below. */
  const LEFT_OUT = ['value', 'checked', 'selected', 'open', 'data-act', 'data-path', 'autofocus', 'inert'];
  const text = (value: string) =>
    value
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/\u00a0/g, '&nbsp;');
  const quoted = (value: string) => `"${text(value).replace(/"/g, '&quot;')}"`;
  const hovered = new Set(document.querySelectorAll(':hover'));

  /** The marks beside the scroll bar are drawn on a canvas. Here they are rectangles. */
  function drawing(canvas: HTMLCanvasElement): string {
    const { width, height } = canvas;
    const pixels = canvas.hidden
      ? undefined
      : canvas.getContext('2d')?.getImageData(0, 0, width, height).data;
    if (!pixels || !width || !height) return '';
    const alphaOf = (y: number) => pixels[(y * width + (width >> 1)) * 4 + 3] ?? 0;
    let rects = '';
    for (let y = 0; y < height; ) {
      const alpha = alphaOf(y);
      let end = y + 1;
      while (end < height && alphaOf(end) === alpha) end += 1;
      if (alpha > 0) {
        const opacity = (alpha / 255).toFixed(2);
        rects += `<rect x="0" y="${y}" width="${width}" height="${end - y}" opacity="${opacity}"></rect>`;
      }
      y = end;
    }
    const own = canvas.getBoundingClientRect();
    const around = (canvas.parentElement as HTMLElement).getBoundingClientRect();
    const place = `left: ${own.left - around.left}px; top: ${own.top - around.top}px; width: ${own.width}px; height: ${own.height}px`;
    return `<svg aria-hidden="true" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" style="position: absolute; ${place}; fill: var(--accent); pointer-events: none;">${rects}</svg>`;
  }

  function attributes(element: Element): string {
    let all = '';
    for (const { name, value } of element.attributes) {
      if (!LEFT_OUT.includes(name)) all += value === '' ? ` ${name}` : ` ${name}=${quoted(value)}`;
    }
    if (element instanceof HTMLInputElement) {
      const isTicked = element.type === 'checkbox' || element.type === 'radio';
      if (!isTicked) all += ` value=${quoted(element.value)}`;
      else if (element.checked) all += ' checked';
    }
    if (element instanceof HTMLOptionElement && element.selected) all += ' selected';
    if (element instanceof HTMLDialogElement) all += ' open';
    if (element === document.activeElement && element !== document.body) {
      all += ` data-focus="${element.matches(':focus-visible') ? 'visible' : 'plain'}"`;
    }
    if (hovered.has(element)) all += ' data-hover="1"';
    return all;
  }

  /** Whether a new line before this element changes nothing: it stands among blocks only. */
  function startsLine(element: Element): boolean {
    const parent = element.parentElement;
    if (!parent || getComputedStyle(element).display.startsWith('inline')) return false;
    if (getComputedStyle(parent).whiteSpace.startsWith('pre')) return false;
    return [...parent.childNodes].every(
      (node) => node instanceof Element && !getComputedStyle(node).display.startsWith('inline'),
    );
  }

  /** How many lines are drawn below the edge depends on the moment, and nobody sees them. */
  function isBelow(element: Element): boolean {
    const viewport = element.matches('.rows > .row') && element.closest('.viewport');
    if (!viewport) return false;
    return element.getBoundingClientRect().top >= viewport.getBoundingClientRect().bottom;
  }

  function write(node: Node, isDrawn: boolean): string {
    if (node instanceof Text) return text(node.data);
    if (!(node instanceof Element) || node.matches('script, style') || isBelow(node)) return '';
    if (node instanceof HTMLCanvasElement) return drawing(node);
    const tag = node.localName;
    const isGone =
      !isDrawn &&
      getComputedStyle(node).display === 'none' &&
      !node.matches('.for-dark, .for-light') &&
      !node.querySelector(':scope > symbol');
    if (isGone && node.matches('dialog, template')) return '';
    const start = `${!isDrawn && startsLine(node) ? '\n' : ''}<${tag}${attributes(node)}>`;
    if (VOID.has(tag)) return start;
    if (isGone) return `${start}</${tag}>`;
    if (node instanceof HTMLTextAreaElement) return `${start}${text(node.value)}</${tag}>`;
    let inner = '';
    for (const child of node.childNodes) inner += write(child, isDrawn || tag === 'svg');
    const whole = `${start}${inner}</${tag}>`;
    return node instanceof HTMLDialogElement ? `\n<div class="bj-backdrop"></div>${whole}` : whole;
  }

  let all = '';
  for (const child of document.body.childNodes) all += write(child, false);
  return all.trim();
}
