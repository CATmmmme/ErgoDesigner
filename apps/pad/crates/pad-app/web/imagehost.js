// 그림 영역 호스트(regions/image.js 의 connect 계약): 그림 파일 고르기 → 문서 옆 .assets 자산 → 그림 영역 op.
// 경로는 열기 대화상자(dialog_pick, 그림 확장자)가 고른 것만 Rust(image_import·image_read)로 간다. 저장 전(이름 없는) 문서는 자산 폴더를 둘 곳이 없어 거절한다.
// 저장 최대 너비·높이를 적으면 image_read 로 받아 image.js 의 shrink(PNG)로 줄인 바이트를 image_put 으로 넣는다. 선택식은 재계산 결과(row.result)가 값이다.
(function (root) {
  const EXTS = ["png", "jpg", "jpeg", "gif", "webp"];
  const FILTER = "그림(png·jpg·gif·webp)";
  const NEED_SAVE = "저장하지 않은 문서입니다 — 그림은 문서 옆 .assets 폴더에 들어가므로 먼저 문서를 저장하세요";
  const starts = (u, head, at = 0) => head.every((b, i) => u[at + i] === b);
  // Rust assets::mime 과 같은 첫 바이트 판별(PNG·JPEG·GIF·WebP). 그 밖은 null.
  function sniff(bytes) {
    const u = new Uint8Array(bytes);
    if (starts(u, [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return "image/png";
    if (starts(u, [0xff, 0xd8, 0xff])) return "image/jpeg";
    if (starts(u, [0x47, 0x49, 0x46, 0x38]) && (u[4] === 0x37 || u[4] === 0x39) && u[5] === 0x61) return "image/gif";
    if (starts(u, [0x52, 0x49, 0x46, 0x46]) && starts(u, [0x57, 0x45, 0x42, 0x50], 8)) return "image/webp";
    return null;
  }
  // 선택식 결과(row.result): 자산 id 글 `"<sha256>"`, 빈 글이면 고른 그림 없음(null), 계산 전이면 null, 오류면 던진다.
  function selectedId(result) {
    if (!result) return null;
    if (result.error) throw new Error(result.error);
    if (result.text === '""') return null;
    const m = /^"([a-f0-9]{64})"$/.exec(result.text || "");
    if (!m) throw new Error("그림 선택식은 자산 id 문자열을 반환해야 합니다");
    return m[1];
  }
  // ctx: { getDoc() → {id, path} | null, image: padImage }
  function create(invoke, ctx) {
    const doc = () => {
      const d = ctx.getDoc();
      if (!d) throw new Error("열린 문서가 없습니다");
      return d;
    };
    return {
      async pick(row, limits) {
        const d = doc();
        if (!d.path) throw new Error(NEED_SAVE);
        const path = await invoke("dialog_pick", { filter: FILTER, exts: EXTS, saving: false });
        if (!path) return null;
        if (!limits) return (await invoke("image_import", { id: d.id, path })).asset_id;
        const bytes = new Uint8Array(await invoke("image_read", { id: d.id, path }));
        const type = sniff(bytes);
        if (!type) throw new Error("지원하지 않는 그림 형식입니다");
        const small = await ctx.image.shrink(new Blob([bytes], { type }), limits.width, limits.height);
        const out = new Uint8Array(await small.arrayBuffer());
        return (await invoke("image_put", out, { headers: { "x-doc-id": d.id } })).asset_id;
      },
      async apply(row, spec) {
        if (!(await row.edit({ op: "kind", kind: "image", region: row.view.id, spec }))) throw new Error("그림 설정을 적용하지 못했습니다");
      },
      async load(row, id) {
        const bytes = new Uint8Array(await invoke("image_load", { id: doc().id, asset: id }));
        const mime = sniff(bytes);
        if (!mime) throw new Error("지원하지 않는 그림 형식입니다");
        return { bytes, mime };
      },
      selected: async (row) => selectedId(row.result),
    };
  }
  const api = { create, sniff, selectedId, NEED_SAVE };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padImageHost = api;
})(typeof window !== "undefined" ? window : globalThis);
