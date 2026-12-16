// Tiny behavioral DOM double; deliberately throws on every HTML parsing sink.
// It tests renderer contracts, not browser layout. No dependency installation.
export class TestElement {
  constructor(tag, ownerDocument) {
    this.tagName = tag.toUpperCase(); this.ownerDocument = ownerDocument;
    this.children = []; this.parentNode = null; this.dataset = {}; this.attributes = new Map();
    this.events = new Map(); this.className = ''; this.value = ''; this.disabled = false; this._text = '';
  }
  set innerHTML(_) { throw new Error('HTML 파싱은 금지예요.'); }
  set outerHTML(_) { throw new Error('HTML 파싱은 금지예요.'); }
  insertAdjacentHTML() { throw new Error('HTML 파싱은 금지예요.'); }
  set textContent(value) { this.replaceChildren(); this._text = String(value); }
  get textContent() { return this._text + this.children.map(n => n.textContent).join(''); }
  append(...nodes) {
    for (const node of nodes) {
      if (!(node instanceof TestElement)) throw new Error('이 테스트에서는 DOM 요소만 append해요.');
      if (node.parentNode) node.remove();
      node.parentNode = this; this.children.push(node);
    }
  }
  replaceChildren(...nodes) {
    for (const n of [...this.children]) n.remove();
    this._text = ''; this.append(...nodes);
  }
  remove() {
    if (this.contains(this.ownerDocument.activeElement)) this.ownerDocument.activeElement = this.ownerDocument.body;
    if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(n => n !== this);
    this.parentNode = null;
  }
  contains(node) { return node === this || this.children.some(n => n.contains(node)); }
  setAttribute(name, value) { this.attributes.set(name, String(value)); }
  getAttribute(name) { return this.attributes.get(name) ?? null; }
  removeAttribute(name) { this.attributes.delete(name); }
  addEventListener(type, handler) {
    if (!this.events.has(type)) this.events.set(type, []);
    this.events.get(type).push(handler);
  }
  focus() { this.ownerDocument.activeElement = this; }
  select() { this.selected = true; }
  querySelectorAll(selector) {
    const matches = node => selector === '[data-path][data-prop]' ? node.dataset.path !== undefined && node.dataset.prop !== undefined : node.tagName.toLowerCase() === selector;
    return walk(this).slice(1).filter(matches);
  }
  async fire(type, values = {}) {
    const event = { target: this, preventDefault() { this.defaultPrevented = true; }, ...values };
    await Promise.all((this.events.get(type) ?? []).map(fn => fn(event)));
    await new Promise(resolve => setImmediate(resolve));
    return event;
  }
}
export function walk(node) { return [node, ...node.children.flatMap(walk)]; }
export function dom() {
  const document = { createElement(tag) { return new TestElement(tag, document); } };
  document.body = document.createElement('body'); document.activeElement = document.body;
  const host = document.createElement('main'); document.body.append(host);
  return { document, host };
}
export const byTag = (node, tag) => walk(node).filter(n => n.tagName === tag.toUpperCase());
export const byText = (node, text) => walk(node).find(n => n.textContent === text);
