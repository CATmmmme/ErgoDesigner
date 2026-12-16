// 그림 영역(I1). 참고처: Material Design 3 접근성·입력 라벨.
// 호스트 연결 계약: pick({width,height}) → fsync 완료 자산 id 또는 null,
// apply(row,spec) → 저널을 거친 kind/set, load(row,id) → {bytes,mime},
// selected(row,spec) → 실제 영역 환경에서 평가한 id. host 가 경로 승인·문서 생명주기를 쥔다.
// C2 app.js 는 아직 사용자 종류의 편집/갱신 hook 이 없어 호스트 연결 전에는 읽기 표시만 한다.
(function (root) {
  let host = null;
  const types = new Set(["image/png", "image/jpeg", "image/gif", "image/webp"]);
  const validId = (id) => typeof id === "string" && /^[a-f0-9]{64}$/.test(id);
  const safeSrc = (src) => typeof src === "string" && /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/]*={0,2}$/.test(src);
  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  function fitSize(w, h, maxW, maxH) {
    if (![w, h, maxW, maxH].every((n) => Number.isSafeInteger(n) && n > 0)) throw new Error("그림 크기는 양의 정수여야 합니다");
    const ratio = Math.min(1, maxW / w, maxH / h);
    return [Math.max(1, Math.floor(w * ratio)), Math.max(1, Math.floor(h * ratio))];
  }
  // 사용자가 고른 상한만 사용한다. PNG 로 축소하므로 품질 계수·손실 압축 기본값은 없다.
  async function shrink(blob, maxW, maxH, platform = root) {
    if (!types.has(blob.type)) throw new Error("지원하지 않는 그림 형식입니다");
    const bitmap = await platform.createImageBitmap(blob);
    try {
      const [w, h] = fitSize(bitmap.width, bitmap.height, maxW, maxH);
      if (w === bitmap.width && h === bitmap.height) return blob;
      const canvas = platform.document.createElement("canvas");
      canvas.width = w; canvas.height = h;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("그림을 축소할 수 없습니다");
      context.drawImage(bitmap, 0, 0, w, h);
      return await new Promise((resolve, reject) => canvas.toBlob((b) => b ? resolve(b) : reject(new Error("그림 축소 저장 실패")), "image/png"));
    } finally { bitmap.close(); }
  }
  function dataURL(bytes, mime) {
    if (!types.has(mime)) throw new Error("지원하지 않는 그림 형식입니다");
    const input = new Uint8Array(bytes);
    let binary = "";
    for (let i = 0; i < input.length; i += 32768) binary += String.fromCharCode(...input.subarray(i, i + 32768));
    return `data:${mime};base64,${root.btoa(binary)}`;
  }
  function figure(doc, spec, src) {
    const box = el(doc, "figure");
    box.className = "pregion image";
    const image = el(doc, "img");
    // 빈 대체 글은 장식 그림으로 취급한다(W3C WAI images tutorial).
    image.alt = typeof spec.alt === "string" ? spec.alt : "";
    image.style.maxWidth = "100%"; image.style.height = "auto";
    if (safeSrc(src)) image.src = src;
    else box.append(el(doc, "span", image.alt || "그림을 불러올 수 없습니다"));
    box.append(image);
    return box;
  }
  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 그림 op 를 보내지 않는다.
    row.out.hidden = true;
    const preview = el(doc, "div");
    const message = el(doc, "div"); message.setAttribute("role", "status");
    const alt = el(doc, "input"); alt.type = "text";
    const select = el(doc, "input"); select.type = "text";
    const width = el(doc, "input"); width.type = "number"; width.min = "1";
    const height = el(doc, "input"); height.type = "number"; height.min = "1";
    const field = (label, input) => { const wrap = el(doc, "label", label); wrap.append(input); return wrap; };
    const pick = el(doc, "button", "그림 선택…"); pick.type = "button";
    const apply = el(doc, "button", "그림 설정 적용"); apply.type = "button";
    let generation = 0;
    row.imageRefresh = async () => {
      const mine = ++generation;
      const spec = row.view.spec || {};
      if (!row.imageDirty) { alt.value = spec.alt || ""; select.value = spec.select || ""; } // 입력 중인 글은 재계산 결과가 덮지 않는다
      preview.replaceChildren(figure(doc, spec));
      pick.disabled = apply.disabled = !host;
      if (!host) { message.textContent = "현재 화면에서는 그림 가져오기를 지원하지 않습니다"; return; }
      try {
        const id = spec.select?.trim() ? await host.selected(row, spec) : spec.asset_id;
        if (!id) { message.textContent = "그림을 선택하세요"; return; }
        if (!validId(id)) throw new Error("지원하지 않는 그림 자산 id 입니다");
        // 같은 자산이면 다시 읽지 않는다(재계산마다 update 가 불려도 그림이 깜박이지 않게).
        if (row.imageLoaded?.id !== id) {
          const asset = await host.load(row, id);
          if (mine !== generation) return;
          row.imageLoaded = { id, src: dataURL(asset.bytes, asset.mime) };
        }
        if (mine !== generation) return;
        preview.replaceChildren(figure(doc, spec, row.imageLoaded.src));
        message.textContent = "";
      } catch (error) { if (mine === generation) message.textContent = String(error.message || error); }
    };
    const change = async (job) => {
      const activeHost = host;
      if (!activeHost || row.imageBusy) return;
      row.imageBusy = true; pick.disabled = apply.disabled = true;
      try { await job(activeHost); }
      catch (error) { message.textContent = String(error.message || error); }
      finally { row.imageBusy = false; pick.disabled = apply.disabled = !host; }
    };
    const settings = () => ({ ...(row.view.spec || {}), alt: alt.value, select: select.value });
    pick.addEventListener("click", () => change(async (h) => {
      const limits = width.value || height.value ? { width: Number(width.value), height: Number(height.value) } : null;
      if (limits) fitSize(limits.width, limits.height, limits.width, limits.height);
      const id = await h.pick(row, limits);
      if (id == null) return; // 취소면 op·기존 그림 모두 유지.
      if (!validId(id)) throw new Error("그림 자산 id 가 올바르지 않습니다");
      await h.apply(row, { ...settings(), asset_id: id });
      row.imageDirty = false;
    }));
    apply.addEventListener("click", () => change(async (h) => { await h.apply(row, settings()); row.imageDirty = false; }));
    for (const input of [alt, select]) input.addEventListener("input", () => { row.imageDirty = true; });
    row.body.append(preview, field("대체 글", alt), field("동적 선택식", select), field("저장 최대 너비(px, 선택)", width), field("저장 최대 높이(px, 선택)", height), el(doc, "p", "축소하면 PNG 정지 그림으로 저장됩니다."), pick, apply, message);
    void row.imageRefresh();
  }
  function print(doc, region) {
    // 인쇄 호스트는 같은 문서 세대의 그림 data URL 을 미리 넣고 디코딩을 기다려야 한다.
    return figure(doc, region.spec || {}, region.image_src);
  }
  const api = { validId, safeSrc, fitSize, shrink, dataURL, figure, draw, print,
    connect(value) {
      if (value && !["pick", "apply", "load", "selected"].every((k) => typeof value[k] === "function")) throw new Error("그림 호스트 계약이 필요합니다");
      host = value;
    },
  };
  if (root.padKinds) root.padKinds.register("image", {
    order: 50, label: "그림", draw, print,
    // 저장 값(row.view.spec)·재계산 결과(선택식)가 바뀌면 다시 맞춘다.
    update: (row) => row.imageRefresh?.(),
    menu: { id: "add-image", icon: "plus", label: "그림 영역 더하기", enabled: (doc) => !!host && !!doc, insert: () => ({ kind: "image" }) },
  });
  root.padImage = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
