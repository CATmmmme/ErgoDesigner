// Mathcad Prime(.mcdx) 가져오기 변환 보고서(W8-5 P5-MC2, 규칙서 docs/mcdx-import.md §3.2·§6): 영역 넣기 메뉴 항목
// → 열기 대화상자(dialog_pick, mcdx) → mcdx_import(Rust 가 파일을 읽어 새 판으로 만든다 — 판 5단계, 보드 설계서 15.3) → 변환 보고서.
// 5단계에서 '의존성 순서로 바꾸기'(미리보기·적용) 화면은 걷었다 — 판은 카드 자리가 읽는 순서라 문서 줄 순서 도구가 쓸모없다(Rust 명령은 남겨 둔다).
// 화면은 앱 안 질문 대화상자(ask)의 글뿐이다 — 새 부품·새 색은 없다.
(function (root) {
  const FILTER = "Mathcad Prime 문서(.mcdx)";
  // 규칙서 §6 손실 코드 이름. 모르는 코드는 코드 그대로 보인다.
  const CODE_LABEL = {
    G1: "참조 미해소", G2: "전역 정의에 가려진 지역 정의", O1: "겹친 영역의 읽는 순서", N1: "범위 변수 끝값 판정", U1: "단위 이름 미해소·가려짐",
    U2: "온도 절대·변화 충돌", R1: "원본 결과값과 다름", F1: "패드에 없는 함수", P1: "프로그램 영역", S1: "솔브 블록·수동 계산 설정",
    X1: "표·그림·그래프 일부 손실", X2: "범위 밖 기능", X3: "포함 참조", V1: "서식 손실", Z1: "알 수 없는 요소",
  };
  // 옮겼지만 사람이 원본과 맞는지 봐야 하는 코드(규칙서 §6 표의 '확인 필요' 성격) `[AI 제안]` — 나머지는 못 옮기거나 바뀐 것(손실).
  const CHECK = new Set(["O1", "N1"]);
  const EXAMPLES = 3; // 코드마다 보이는 예 `[AI 제안]`

  const more = (n, unit) => (n > 0 ? [`  …외 ${n}${unit}`] : []);
  const at = (i) => `(왼쪽 ${i.left}, 위 ${i.top})`;

  // 가져오기 응답의 report → 대화상자 글. 손실·확인 필요 항목은 코드별로 묶고 예를 몇 개만 보인다.
  function summarizeImport(report) {
    const r = report ?? {};
    const items = r.items ?? [];
    const lines = [`영역 ${r.regions ?? 0}개 · 정의 ${r.definitions ?? 0}개(다시 정의 ${r.redefinitions ?? 0}개, 전역 ${r.globals ?? 0}개)를 가져왔습니다.`];
    if (r.board) lines.push(`새 판으로 열었습니다 — 카드 ${r.board.cards ?? 0}장${r.board.groups ? ` · 묶음 ${r.board.groups}개` : ""}. 저장하면 판(.odboard)이 됩니다.`);
    if (!items.length) lines.push("옮기지 못했거나 확인할 항목은 없습니다.");
    for (const [title, test] of [["옮기지 못했거나 바뀐 항목", (c) => !CHECK.has(c)], ["원본과 맞는지 확인할 항목", (c) => CHECK.has(c)]]) {
      const groups = new Map();
      for (const i of items.filter((x) => test(x.code))) groups.set(i.code, [...(groups.get(i.code) ?? []), i]);
      if (!groups.size) continue;
      lines.push("", `${title} ${[...groups.values()].reduce((n, g) => n + g.length, 0)}건`);
      for (const [code, list] of groups) {
        lines.push(`${[code, CODE_LABEL[code]].filter(Boolean).join(" ")} — ${list.length}건`);
        for (const i of list.slice(0, EXAMPLES)) lines.push(`  · ${i.region ? `${i.region} ${at(i)}: ` : ""}${i.message}`);
        lines.push(...more(list.length - EXAMPLES, "건"));
      }
    }
    return { text: lines.join("\n"), count: items.length };
  }

  // ctx: { drain() → 열기 대기열을 비운 뒤 끝나는 약속, say(text, isError), ask(text, labels, opts) → 고른 이름 }
  function install(document, invoke, ctx) {
    const pop = document.getElementById("add-pop");
    if (!pop || typeof pop.append !== "function" || !invoke) return null;
    const item = (id, label, title) => {
      const b = document.createElement("button");
      b.className = "mi";
      b.id = id;
      b.setAttribute("role", "menuitem");
      b.title = title;
      const lb = document.createElement("span");
      lb.className = "lb";
      lb.textContent = label;
      b.append(lb);
      return b;
    };
    const imp = item("mcdx-import", "Mathcad 문서(.mcdx) 가져오기…", "Mathcad Prime 문서를 새 판으로 가져오고 변환 보고서를 보기 (원본 파일은 읽기만 함)");
    pop.append(imp);
    async function runImport() {
      try {
        const path = await invoke("dialog_pick", { filter: FILTER, exts: ["mcdx"], saving: false });
        if (!path) return null; // 취소
        const done = await invoke("mcdx_import", { path });
        await ctx.drain?.(); // 새 판이 탭에 열린 뒤에 보고서를 보인다
        const s = summarizeImport(done.report);
        await ctx.ask(s.text, ["닫기"], { stacked: true, focusIndex: 0 });
        return s;
      } catch (e) {
        ctx.say(String(e), true);
        return null;
      }
    }
    imp.onclick = runImport;
    return { runImport, imp };
  }

  const api = { summarizeImport, install, CODE_LABEL };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padMcdx = api;
})(typeof window !== "undefined" ? window : globalThis);
