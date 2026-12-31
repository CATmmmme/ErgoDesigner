// 견본 계산기(R0768): 부품 선정과 아무 관계 없는 가장 작은 화면. 창구 넷을 모두 쓴다 — 새 계산기를 만들 때 본보기이고, 앱 시험이 이 팩으로 창구를 본다.
// 계산(팩의 wasm)은 받은 입력을 그대로 돌려주는 시험용이라, 답이 온 것을 보이려고 돌아온 값으로 넓이를 적는다.
(function () {
  "use strict";
  const ce = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
  const BLANK = { a: "", b: "" };
  let state = { ...BLANK }, reply = null, app = null, other = null, asked = 0;

  // ---- 그리기 ----
  const root = ce("main", "sample");
  const box = (key, label) => {
    const row = ce("label", "sample-row", label);
    const input = ce("input", "wb-in");
    input.id = key;
    input.addEventListener("input", () => { state = { ...state, [key]: input.value }; edited(key); });
    input.addEventListener("change", () => app?.stepEnd());
    row.append(input);
    return row;
  };
  const out = ce("p", "sample-out");
  out.id = "out";
  const cmp = ce("p", "wb-dim");
  cmp.id = "cmp";
  root.append(box("a", "가로 (mm)"), box("b", "세로 (mm)"), out, cmp);
  document.body.append(root);

  const inputOf = (s) => ({ a: Number(s.a), b: Number(s.b) });
  const ready = (s) => s.a.trim() !== "" && s.b.trim() !== "" && Number.isFinite(Number(s.a)) && Number.isFinite(Number(s.b));
  const area = (r) => `${r.a * r.b} mm²`;
  const listOf = () => (reply ? [{ label: "넓이", text: area(reply), tone: reply.a * reply.b > 0 ? "ok" : "warn" }] : []);
  function paint() {
    for (const k of ["a", "b"]) { const e = document.getElementById(k); if (e.value !== state[k]) e.value = state[k]; }
    out.textContent = reply ? `넓이 ${area(reply)}` : ready(state) ? "계산 중…" : "가로와 세로를 넣으세요.";
    cmp.textContent = other ? `비교: ${other.name} — ${other.state.a} × ${other.state.b}` : "";
  }

  // ---- 앱과 주고받기 ----
  async function calc() {
    const mine = ++asked, at = state;
    reply = null;
    paint();
    if (!ready(at)) return;
    try {
      const r = await app.run(inputOf(at), "live");
      if (mine !== asked) return;
      reply = r;
      app.list({ for: at, list: listOf() });
    } catch (e) {
      if (mine === asked) { paint(); out.textContent = `계산하지 못했습니다: ${e.message}`; }
      return;
    }
    paint();
  }
  const blank = () => state.a === "" && state.b === "";
  function edited(group) {
    app.changed({ state, group, blank: blank() });
    calc();
  }

  window.ergoScreen.start({
    format: 1,
    open(a) { app = a; },
    set({ state: next }) { state = next ? { a: String(next.a), b: String(next.b) } : { ...BLANK }; paint(); calc(); },
    flush: () => ({ state, blank: blank(), list: listOf() }),
    focus() { document.getElementById("a").focus(); },
    compare(o) { other = o; paint(); },
    async make({ title }) {
      if (!ready(state)) throw new Error("가로와 세로가 있어야 문서에 넣을 수 있습니다");
      const at = state, r = await app.run(inputOf(at));
      return {
        state: at,
        card: [{ k: "key", text: area(r), badge: { text: "견본", tone: "ok" } }],
        report: [
          { k: "head", text: title },
          { k: "facts", items: [{ label: "가로", text: `${r.a} mm` }, { label: "세로", text: `${r.b} mm` }] },
          { k: "step", name: "넓이", ref: "견본", expr: `A = a * b = ${r.a} * ${r.b}`, result: area(r) },
        ],
      };
    },
  });
  paint();
})();
