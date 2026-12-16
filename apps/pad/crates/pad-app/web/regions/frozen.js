// 정적 영역(배포용 저장, 파일 판 1.5): 식·입력 없이 저장 시점 결과만 보인다. 결과 줄은 기존 영역 결과 줄(app.js row.out)이 그리고
// 이 종류는 머리띠 글(원래 종류·해시 앞자리)만 더한다 — 편집 단추는 없다(Rust 가 이 영역을 겨냥한 편집을 모두 거부한다).
// spec 은 {kind, sha256, result, values}(pad-core regions/frozen.rs). 인쇄는 결과 글 하나만 찍는다.
(function (root) {
  const KIND_NAMES = { math: "수식", table: "표", selector: "선정기", program: "프로그램", solve: "풀이", plot: "그래프", analysis: "해석", mechanism: "기구", drawing: "도면", image: "그림", control: "조절", include: "불러오기", verify: "검증", block: "블록", cite: "교재 인용" };
  const kindName = (kind) => KIND_NAMES[kind] || String(kind ?? "");
  // 해시는 앞 12자만(같은 입력인지 눈으로 대조하는 용도, 식을 되살릴 수 없다).
  const shortHash = (spec) => (typeof spec?.sha256 === "string" ? spec.sha256.slice(0, 12) : "");
  function resultText(result) {
    if (!result) return "";
    return result.error ? String(result.error) : String(result.text ?? "");
  }
  function band(document, view) {
    const box = document.createElement("p");
    box.className = "static frozen";
    const hash = shortHash(view.spec);
    box.textContent = `배포용 저장본 — ${kindName(view.spec?.kind)} 영역의 식·입력은 들어 있지 않고 저장 시점 결과만 보입니다${hash ? ` (입력 해시 ${hash})` : ""}`;
    box.setAttribute("role", "note");
    return box;
  }
  const def = {
    label: "정적",
    // 고치는 단추가 없다.
    tools: () => [],
    draw(row) {
      row.mode = "keep";
      row.body.append(band(row.body.ownerDocument || root.document, row.view));
    },
    print(document, region, ctx) {
      const box = document.createElement("div");
      box.className = "pregion frozen";
      const shown = ctx?.results?.[region.id] ?? region.spec?.result;
      box.textContent = resultText(shown);
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("frozen", def);
  if (typeof module === "object" && module.exports) module.exports = { shortHash, resultText, band, def };
})(typeof window !== "undefined" ? window : globalThis);
