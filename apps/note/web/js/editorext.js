// 편집기 확장 고리(2차 A·B 공용): 다른 모듈이 CodeMirror 6 확장을 등록하면 editor.js 가 편집기를 만들 때 모아 넣는다.
// fn(ctx) → CM6 extension(또는 배열·null). ctx = { opts(createEditor 에 준 것), livePreview(켜짐 여부) }.
const registry = [];

/** 확장 등록. 같은 함수를 두 번 넣어도 한 번만. 돌려줌: 등록 해제 함수 */
export function registerEditorExtension(fn) {
  if (typeof fn !== "function") throw new TypeError("registerEditorExtension: 함수가 필요해요");
  if (!registry.includes(fn)) registry.push(fn);
  return () => { const i = registry.indexOf(fn); if (i >= 0) registry.splice(i, 1); };
}

/** 등록된 확장을 모아 배열로. 한 확장이 실패해도 편집기는 열린다(콘솔 경고만). */
export function editorExtensions(ctx = {}) {
  const out = [];
  for (const fn of registry) {
    try {
      const ext = fn(ctx);
      if (ext) out.push(ext);
    } catch (e) {
      console.warn("편집기 확장을 넣지 못했어요:", e);
    }
  }
  return out;
}
