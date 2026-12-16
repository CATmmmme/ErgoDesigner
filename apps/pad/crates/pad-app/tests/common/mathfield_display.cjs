// Rust 시험이 실제 mathfield.js 표시 명령 전후의 LaTeX 를 받아 계산기에 넘기는 창 없는 어댑터.
// 시험용 숫자·식은 grammar.md §8·§9 연산자 계약을 확인할 뿐 공학 계산식을 추가하지 않는다.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

function displaySamples(latex, mathlive) {
  class Element {
    constructor() {
      this.value = latex; this.macros = {}; this.keybindings = []; this.inlineShortcuts = {}; this.menuItems = [];
      this.selection = { ranges: [[0, 1]] }; this.style = {}; this.listeners = {};
    }
    getValue(a) { return Array.isArray(a) ? "m" : this.value; }
    addEventListener(k, fn) { (this.listeners[k] ||= []).push(fn); }
    setAttribute() {}
    after(el) { this.preview = el; }
  }
  const window = { MathLive: mathlive || { convertLatexToMarkup: (s) => s }, MathfieldElement: {} };
  const document = { createElement: () => new Element() };
  vm.runInNewContext(fs.readFileSync(process.env.PAD_MATHFIELD_SOURCE || path.join(__dirname, "../../web/mathfield.js"), "utf8"), { window, document });
  const state = {}, f = window.padMath.field(() => {}, { display: state });
  const samples = [];
  for (const label of window.padMath.labels) {
    f.menuItems.find((m) => m.id === "pad-labels").submenu.find((m) => m.id === `pad-label-${label.id}`).onMenuSelect();
    for (let n = 0; n < 2; n++) {
      f.menuItems.find((m) => m.id === "pad-wrap").onMenuSelect();
      samples.push({ label: label.id, wrap: state.wrap, before: latex, after: f.value });
    }
  }
  return { samples, html: f.preview.innerHTML, api: window.padMath };
}

module.exports = { displaySamples };
if (require.main === module) {
  if (process.argv[2] === "--lines") {
    for (const sample of displaySamples(process.argv[3]).samples) process.stdout.write(`${sample.label}\t${sample.wrap}\t${sample.after}\n`);
  } else process.stdout.write(JSON.stringify(JSON.parse(process.argv[2]).map((latex) => displaySamples(latex).samples)));
}
