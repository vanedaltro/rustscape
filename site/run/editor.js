// A field for text with numbers of lines, colours and marks at mistakes. The
// text itself stays in an ordinary field, so that keys, undo and screen readers
// work as everywhere; what is coloured lies behind it.

const WORDS = 'parameters|variables|nodes|inputs|outputs|components|branches|connections|equations|intermediates|events|modecharts|modes|mode|transitions|entry|annotations|definitions|bodies|joints|constraints|contacts|ports|sensors';
const TOKEN = new RegExp([
  /(?<c>%.*|\.\.\..*)/.source,
  /(?<s>(?<![\w)\]}'.])'(?:[^']|'')*'?|"(?:[^"]|"")*"?)/.source,
  /(?<n>(?<![\w.])(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?(?!\w))/.source,
  `(?<k>(?<=^\\s*)(?:component|mechanism|domain|function|enumeration|import|edition)\\b|(?<=^\\s*)(?:${WORDS})\\b(?!\\s*[=.])|(?<![\\w.])(?:if|elseif|else|end|for|let|in|when|elsewhen|true|false|inf|pi)\\b|(?<![\\w.])(?:der|time|assert|connect|delay|tablelookup|integ|value|edge|initialevent)\\b(?=\\s*\\())`,
].join('|'), 'g');

const safe = (text) => text.replace(/&/g, '&amp;').replace(/</g, '&lt;');

/** The parts of a line with the names of their colours. */
function parts(line) {
  const list = [];
  let last = 0;
  for (const found of line.matchAll(TOKEN)) {
    if (found.index > last) list.push(['', line.slice(last, found.index)]);
    list.push([Object.entries(found.groups).find(([, text]) => text !== undefined)[0], found[0]]);
    last = found.index + found[0].length;
  }
  if (last < line.length) list.push(['', line.slice(last)]);
  return list;
}

/** A coloured line. `bad` is the column of a mistake, counted from zero. */
function coloured(line, bad) {
  const until = bad === undefined ? 0 : bad + Math.max(1, /^(\w+|[=<>~]+)?/.exec(line.slice(bad))[0].length);
  let place = 0, html = '';
  for (const [kind, text] of parts(line)) {
    // A part that contains the beginning or the end of the mark is cut there.
    const cuts = [bad, until].map((cut) => cut - place).filter((cut) => cut > 0 && cut < text.length);
    let from = 0;
    for (const to of [...cuts, text.length]) {
      const marked = place + from >= bad && place + from < until;
      const names = [kind, marked ? 'e' : ''].filter(Boolean).join(' ');
      const own = safe(text.slice(from, to));
      html += names ? `<span class="${names}">${own}</span>` : own;
      from = to;
    }
    place += text.length;
  }
  return html + (bad >= line.length ? '<span class="e"> </span>' : '');
}

export class Editor {
  constructor({ text, shown, lines }, changed) {
    Object.assign(this, { text, shown, lines, marks: new Map() });
    text.addEventListener('input', () => {
      this.marks.clear();
      this.draw();
      changed();
    });
    text.addEventListener('scroll', () => this.follow());
    text.addEventListener('keydown', (event) => this.indent(event));
  }

  get value() {
    return this.text.value;
  }

  /** Replaces everything, so that undo brings the old text back. */
  replace(text) {
    const focused = document.activeElement;
    this.text.focus({ preventScroll: true });
    this.text.select();
    if (!this.text.value || !document.execCommand('insertText', false, text)) this.text.value = text;
    this.text.setSelectionRange(0, 0);
    this.text.scrollTop = 0;
    focused?.focus({ preventScroll: true });
    this.marks.clear();
    this.draw();
  }

  /** Marks mistakes, each with a line and a column counted from one. */
  mark(places) {
    this.marks = new Map(places.map(({ line, column }) => [line - 1, column - 1]).reverse());
    this.draw();
  }

  /** Puts the cursor at a place and shows it. */
  go({ line, column }) {
    const before = this.value.split('\n').slice(0, line - 1);
    const at = before.reduce((sum, own) => sum + own.length + 1, 0) + column - 1;
    this.text.focus();
    this.text.setSelectionRange(at, at);
    const height = parseFloat(getComputedStyle(this.text).lineHeight);
    this.text.scrollTop = Math.max(0, (line - 1) * height - this.text.clientHeight / 2);
    this.follow();
  }

  /** A new line begins below the beginning of the last one. */
  indent(event) {
    if (event.key !== 'Enter' || event.isComposing || event.ctrlKey || event.metaKey || event.altKey) return;
    const { value, selectionStart: at } = this.text;
    const space = /^[ \t]*/.exec(value.slice(value.lastIndexOf('\n', at - 1) + 1, at))[0];
    if (space && document.execCommand('insertText', false, `\n${space}`)) event.preventDefault();
  }

  draw() {
    const lines = this.value.split('\n');
    this.shown.innerHTML = lines.map((line, k) => coloured(line, this.marks.get(k))).join('\n') + '\n';
    this.lines.innerHTML = lines.map((_, k) => (this.marks.has(k) ? `<b>${k + 1}</b>` : k + 1)).join('\n') + '\n';
    this.follow();
  }

  follow() {
    this.shown.scrollTop = this.lines.scrollTop = this.text.scrollTop;
    this.shown.scrollLeft = this.text.scrollLeft;
    // The field can be scrolled further by the size of its bars.
    this.shown.style.right = `${this.text.offsetWidth - this.text.clientWidth}px`;
    this.shown.style.bottom = this.lines.style.marginBottom = `${this.text.offsetHeight - this.text.clientHeight}px`;
  }
}
