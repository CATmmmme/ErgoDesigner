// 노트 안 찾기(Ctrl+F)의 뜻 줄(R0747, ErgoDesigner docs/연동.md §19): CodeMirror 찾기 패널 아래에 "뜻 n곳 ‹ ›" 줄을 붙이고, 글자 일치를 다 돈 뒤 Enter 로 뜻이 맞은 문단을 이어 다닌다.
// 문단은 글자 칠(배경)을 쓰지 않고 왼쪽 가장자리에 얇은 세로 줄(`cm-ergoSense`) 하나만 두고 세로 가운데로 굴린다(R0747 11 — 뜻은 강조 없이).
// 뜻 찾기를 못 쓰면(단독판·모델 없음·오류) 줄을 만들지 않아 평소 찾기 그대로다. 한글 조합 중에는 묻지 않고(조합 Enter 는 CM 으로 넘김) 글을 고치면 칠을 거둔다. 칠은 화면 Decoration 뿐이라 글(md)은 그대로다.
import { StateField, StateEffect, ViewPlugin, Decoration, EditorView, getSearchQuery } from "../vendor/codemirror/codemirror-6.bundle.js";
import { isImeKeyEvent } from "./ime.js";

/** 값: null 또는 {from, to} — 칠할 줄 번호(1부터, 양 끝 포함) */
export const setSenseMark = StateEffect.define();
const markField = StateField.define({
  create: () => null,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setSenseMark)) return e.value;
    return tr.docChanged ? null : v;
  },
});
const lineDeco = Decoration.line({ class: "cm-ergoSense" });

/** 문단의 끝 줄(1부터): 시작 줄에서 빈 줄 앞까지 */
export function paragraphEnd(doc, startLine) {
  let n = Math.max(1, Math.min(doc.lines, startLine));
  if (doc.line(n).text.trim() === "") return n;
  while (n < doc.lines && doc.line(n + 1).text.trim() !== "") n++;
  return n;
}


/** 찾기 칸의 글자 일치 시작 위치들 — CodeMirror 가 쓰는 찾기 질문(`getSearchQuery`)의 커서로 센다. `\t`·`\\` 표기·낱말 상자 경계까지 CodeMirror 와 같은 셈이다(R0747 2회차 2·3) */
export function textMatchStarts(state) {
  const spec = getSearchQuery(state);
  if (!spec || !spec.valid || !spec.search) return [];
  const out = [], cur = spec.getCursor(state);
  for (let r = cur.next(); !r.done; r = cur.next()) { if (r.value.to > r.value.from) out.push(r.value.from); if (out.length >= 5000) break; }
  return out;
}

const SEARCH_DEBOUNCE = 300;
const LONG_PARAGRAPH = 12; // 이보다 긴 문단은 시작 줄을 가운데로

/**
 * 확장 하나. ask(q, text) → Promise<[{line(0부터), snippet}] | null> — null 이면 뜻 줄을 안 보인다.
 */
export function senseFind(ask) {
  const painter = EditorView.decorations.compute([markField], (state) => {
    const m = state.field(markField, false);
    if (!m) return Decoration.none;
    const out = [];
    for (let n = m.from; n <= m.to; n++) out.push(lineDeco.range(state.doc.line(n).from));
    return Decoration.set(out);
  });
  const plugin = ViewPlugin.fromClass(class {
    constructor(view) {
      this.view = view; this.seq = 0; this.timer = 0; this.hits = []; this.idx = -1; this.sense = false;
      this.panel = null; this.strip = null; this.input = null; this.composing = false; this.askedDoc = null; this.seen = new Set(); this.seenKey = "";
      this.obsTop = new MutationObserver(() => this.watchPanels());
      this.obsTop.observe(view.dom, { childList: true });
      this.obsPanels = new MutationObserver(() => this.sync());
      this.watchPanels();
    }
    watchPanels() {
      const box = this.view.dom.querySelector(".cm-panels");
      if (box && box !== this.box) { this.box = box; this.obsPanels.disconnect(); this.obsPanels.observe(box, { childList: true, subtree: true }); }
      this.sync();
    }
    sync() {
      const panel = this.view.dom.querySelector(".cm-search");
      if (panel === this.panel) return;
      if (this.panel) this.detach();
      if (panel) this.attach(panel);
    }
    attach(panel) {
      this.panel = panel;
      this.input = panel.querySelector("[name=search]");
      if (!this.input) return;
      this.onInput = () => { if (!this.composing) this.queue(); };
      this.onStart = () => { this.composing = true; };
      this.onEnd = () => { this.composing = false; this.queue(); };
      this.onKey = (e) => this.key(e);
      this.input.addEventListener("input", this.onInput);
      this.input.addEventListener("compositionstart", this.onStart);
      this.input.addEventListener("compositionend", this.onEnd);
      this.input.addEventListener("keydown", this.onKey, true);
      this.rep = panel.querySelector("input[name=replace]"); // 편집 상태에만 있다
      this.onRepKey = (e) => { if (isImeKeyEvent(e)) return; if (this.sense && e.key === "Enter") { e.preventDefault(); e.stopImmediatePropagation(); } }; // 뜻 문단을 보는 동안 한 곳 바꾸기를 막는다
      this.rep?.addEventListener("keydown", this.onRepKey, true);
      this.queue();
    }
    detach() {
      clearTimeout(this.timer); this.seq++;
      if (this.input) {
        this.input.removeEventListener("input", this.onInput);
        this.input.removeEventListener("compositionstart", this.onStart);
        this.input.removeEventListener("compositionend", this.onEnd);
        this.input.removeEventListener("keydown", this.onKey, true);
      }
      this.rep?.removeEventListener("keydown", this.onRepKey, true); this.rep = null;
      this.strip?.remove();
      this.panel = this.input = this.strip = null; this.hits = []; this.idx = -1; this.sense = false;
      this.clearMark();
    }
    clearMark() { if (this.view.state.field(markField, false)) queueMicrotask(() => { if (this.view.dom.isConnected && this.view.state.field(markField, false)) this.view.dispatch({ effects: setSenseMark.of(null) }); }); }
    update(u) {
      if (u.docChanged && this.panel) { this.hits = []; this.idx = -1; this.sense = false; this.seen.clear(); this.render(); this.queue(); }
    }
    destroy() { this.obsTop.disconnect(); this.obsPanels.disconnect(); if (this.panel) this.detach(); }

    queue() {
      clearTimeout(this.timer);
      const q = this.input ? this.input.value.trim() : "", seq = ++this.seq;
      // 질문이 바뀌면 옛 뜻 문단 칠·이어 보기를 바로 거둔다(R0747 결함 8) — 새 답이 오기 전 옛 hits 로 이동하지도 않게 비운다
      this.hits = []; this.idx = -1; this.sense = false; this.seen.clear(); this.render(); this.clearMark();
      if (!q) return;
      this.timer = setTimeout(async () => {
        const doc = this.view.state.doc;
        let hits = null;
        try { hits = await ask(q, doc.toString()); } catch { hits = null; }
        if (seq !== this.seq || !this.panel || this.view.state.doc !== doc) return; // 그 사이 질문·글이 바뀌었다
        this.hits = hits && hits.length ? hits : []; this.idx = -1; this.sense = false;
        this.render();
      }, SEARCH_DEBOUNCE);
    }

    /** 뜻 문단을 보는 동안은 '바꾸기'(지금 고른 글자 일치 한 곳)를 막는다 — 보이는 곳과 바뀌는 곳이 달라서다(패드와 같다). 모두 바꾸기는 글자 일치 전부라 그대로 둔다 */
    syncReplace() {
      const b = this.panel?.querySelector("button[name=replace]");
      if (!b) return;
      b.disabled = this.sense;
      if (this.sense) b.title = "뜻 문단을 보는 동안은 쓸 수 없어요 — 글자 일치로 돌아오면 돼요"; else b.removeAttribute("title");
    }

    render() {
      if (!this.panel) return;
      this.syncReplace();
      if (!this.hits.length) { this.strip?.remove(); this.strip = null; return; }
      if (!this.strip) {
        const el = (tag, props) => Object.assign(document.createElement(tag), props);
        const prev = el("button", { type: "button", name: "sense-prev", textContent: "‹", title: "이전 뜻 일치" }), next = el("button", { type: "button", name: "sense-next", textContent: "›", title: "다음 뜻 일치" });
        prev.setAttribute("aria-label", "이전 뜻 일치"); next.setAttribute("aria-label", "다음 뜻 일치");
        prev.addEventListener("click", () => this.step(-1)); next.addEventListener("click", () => this.step(1));
        this.strip = el("div", { className: "cm-sense", role: "group" });
        this.strip.setAttribute("aria-label", "뜻으로 맞은 문단"); this.strip.setAttribute("aria-live", "polite"); // 뜻 문단으로 옮기면 읽어 준다(R0747 결함 13)
        this.strip.append(el("span", { className: "kind-badge sense", textContent: "뜻" }), el("span", { className: "cm-sense-count" }), prev, next, el("span", { className: "cm-sense-snip" }));
        this.panel.append(this.strip);
      }
      const n = this.hits.length;
      const kind = this.kindNow(), badge = this.strip.querySelector(".kind-badge");
      badge.textContent = kind; badge.classList.toggle("sense", kind !== "글자");
      this.strip.querySelector(".cm-sense-count").textContent = this.idx < 0 ? `${n}곳` : `${this.idx + 1}/${n}`;
      this.strip.querySelector(".cm-sense-snip").textContent = this.idx < 0 ? "Enter 로 글자 일치 다음에 이어 봐요" : (this.hits[this.idx].snippet || "");
    }

    /** 지금 보는 곳의 표시 — 글자 일치를 도는 중 '글자', 뜻 문단이면 '뜻', 그 문단에 글자 일치도 있으면 '글자·뜻'(R0747 결함 12) */
    kindNow() {
      if (!this.sense || !this.hits[this.idx]) return "글자";
      const doc = this.view.state.doc, from = Math.max(1, Math.min(doc.lines, this.hits[this.idx].line + 1)), to = paragraphEnd(doc, from);
      const a = doc.line(from).from, b = doc.line(to).to;
      return this.matchStarts().some((x) => x >= a && x <= b) ? "글자·뜻" : "뜻";
    }
    /** 지금 CodeMirror 찾기 질문으로 본 글자 일치 시작 위치들 */
    matchStarts() { return textMatchStarts(this.view.state); }

    /** i 번째 뜻 문단을 칠하고 가운데로 — 찾기 입력칸의 초점은 그대로 */
    show(i) {
      const doc = this.view.state.doc, h = this.hits[i];
      if (!h) return;
      this.idx = i; this.sense = true;
      const from = Math.max(1, Math.min(doc.lines, h.line + 1)), to = paragraphEnd(doc, from);
      const at = to - from + 1 <= LONG_PARAGRAPH ? Math.floor((doc.line(from).from + doc.line(to).to) / 2) : doc.line(from).from;
      this.view.dispatch({ effects: [setSenseMark.of({ from, to }), EditorView.scrollIntoView(at, { y: "center" })] });
      this.render();
    }
    /** 뜻 이어 보기를 마치고 글자 일치(고른 자리)로 돌아온다 */
    leave() {
      this.sense = false; this.idx = -1; this.seen.clear();
      this.view.dispatch({ effects: [setSenseMark.of(null), EditorView.scrollIntoView(this.view.state.selection.main.head, { y: "center" })] });
      this.render();
    }
    /** 단추: 뜻 문단 사이를 다닌다(돌아 나가지 않고 끝에서 끝으로) */
    step(d) {
      const n = this.hits.length;
      if (!n) return;
      this.show(this.idx < 0 ? (d > 0 ? 0 : n - 1) : (this.idx + d + n) % n);
    }
    key(e) {
      if (e.key !== "Enter" || isImeKeyEvent(e) || e.ctrlKey || e.altKey || e.metaKey || !this.hits.length) return; // 조합 Enter 는 CM 이 받는다
      const fwd = !e.shiftKey;
      if (this.sense) { // 뜻 문단 이어 보기 중: CM 의 다음 글자 일치로 새지 않게 막고 우리가 이동
        e.preventDefault(); e.stopImmediatePropagation();
        const j = this.idx + (fwd ? 1 : -1);
        if (j < 0 || j >= this.hits.length) this.leave(); else this.show(j);
        return;
      }
      // 글자 일치를 모두 한 번씩 지났을 때(지난 수 = 전체 수)에야 뜻으로 넘어간다. 한 번도 안 지난 채 CodeMirror 가 되감는 일(커서가 마지막 일치 뒤일 때)로는 넘어가지 않는다(R0747 결함 3)
      const starts = this.matchStarts(), sp = getSearchQuery(this.view.state), key = `${sp.search}\u0000${this.view.state.doc.length}\u0000${+sp.caseSensitive}${+sp.regexp}${+sp.wholeWord}${+sp.literal}`;
      if (key !== this.seenKey) { this.seen.clear(); this.seenKey = key; }
      if (!starts.length || this.seen.size >= starts.length) {
        e.preventDefault(); e.stopImmediatePropagation();
        this.seen.clear();
        this.show(fwd ? 0 : this.hits.length - 1);
        return;
      }
      setTimeout(() => { if (this.panel && !this.sense) this.seen.add(this.view.state.selection.main.from); }, 0);
    }
  });
  return [markField, painter, plugin];
}
