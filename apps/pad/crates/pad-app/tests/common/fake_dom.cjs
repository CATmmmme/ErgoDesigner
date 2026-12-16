// 시험 여러 개가 글자까지 똑같이 들고 있던 가짜 DOM 요소. 흉내 낸 범위가 다른 시험은 자기 파일에 따로 둔다.
const { guardReadonly } = require("./readonly_guard.cjs");

// 이름은 쓰이는 모양을 따른다: 메뉴·보고서 시험(El) / 영역 종류 시험(Element) / 그래프 화면 시험(PlotEl).

/** 메뉴 항목·보고서 줄: 자식·속성·click 만. 만들 때 인자는 태그 하나. */
class El {
  constructor(tag) {
    Object.assign(this, { tag, className: "", textContent: "", children: [], attrs: {}, id: "", title: "", hidden: false });
  }
  append(...x) { this.children.push(...x); }
  setAttribute(k, v) { this.attrs[k] = v; }
  click() { return this.onclick?.(); }
}

/** 영역 종류(program·solve) 시험: 입력 칸 속성·이벤트 등록·fire. 만들 때 인자는 태그와 문서. */
class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", hidden: false, disabled: false, readOnly: false });
  }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  fire(name, extra = {}) { const e = { key: "", preventDefault() { this.prevented = true; }, ...extra }; for (const fn of this.events[name] || []) fn(e); return e; }
}

/** 그래프 화면 시험(web_plot_px3·px3b): dataset·innerHTML·remove·querySelectorAll. 만들 때 인자는 태그와 문서. */
class PlotEl {
  constructor(tag, doc) { this.tag = tag; this.ownerDocument = doc; this.style = {}; this.children = []; this.dataset = {}; this.attrs = {}; this.textContent = ""; this.innerHTML = ""; this.value = ""; this.hidden = false; this.isConnected = true; this.onchange = null; }
  append(...c) { this.children.push(...c); }
  replaceChildren(...c) { this.children = c; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener() {}
  remove() { this.isConnected = false; }
  querySelectorAll(tag) { return this.children.flatMap((c) => [...(c.tag === tag ? [c] : []), ...c.querySelectorAll(tag)]); }
}

for (const C of [El, Element, PlotEl]) guardReadonly(C); // 읽기 전용 속성 대입은 진짜 DOM 처럼 던진다(readonly_guard.cjs)

module.exports = { El, Element, PlotEl };
