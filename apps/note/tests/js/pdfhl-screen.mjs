// 합성 PDF 만 사용한다. xref 를 실제 바이트 위치로 쓰고, 큰 판은 빈 공간을 조각 읽기로만 흉내 낸다.
export function pdfFixture(size = 0) {
  const objects = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R 6 0 R] /Count 2 >>",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>",
    "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>", "",
    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate 90 /Resources << /Font << /F1 4 0 R >> >> /Contents 7 0 R >>", ""];
  for (const [i, content] of [[4, "BT /F1 20 Tf 72 700 Td (Highlight this sample text) Tj 0 -30 Td (Second line for selection) Tj ET"],
    [6, "BT /F1 20 Tf 72 700 Td (Rotated page sample) Tj ET"]]) objects[i] = `<< /Length ${content.length} >>\nstream\n${content}\nendstream`;
  let head = "%PDF-1.7\n", offsets = [0];
  objects.forEach((o, i) => { offsets.push(head.length); head += `${i + 1} 0 obj\n${o}\nendobj\n`; });
  // 큰 빈 공간은 길이가 명시된 미사용 스트림으로 만든다. 객체 사이를 공백으로
  // 채우면 파서의 다음 토큰 탐색이 600MB 끝까지 읽어야 하므로 조각 읽기 시험이 아니다.
  if (size) offsets.push(head.length);
  const entries = offsets.length;
  const xref = `xref\n0 ${entries}\n0000000000 65535 f \n` + offsets.slice(1).map((v) => String(v).padStart(10, "0") + " 00000 n \n").join("") + `trailer\n<< /Size ${entries} /Root 1 0 R >>\nstartxref\n`;
  let tailAt = head.length, tail = xref + tailAt + "\n%%EOF\n";
  if (size) {
    let xrefAt = size;
    for (let i = 0; i < 4; i++) xrefAt = size - (xref.length + String(xrefAt).length + 7);
    tail = "\nendstream\nendobj\n" + xref + xrefAt + "\n%%EOF\n";
    tailAt = size - tail.length;
    let length = size, prefix;
    for (let i = 0; i < 4; i++) {
      prefix = `8 0 obj\n<< /Length ${length} >>\nstream\n`;
      length = tailAt - head.length - prefix.length;
    }
    head += prefix;
  }
  return { head, tail, tailAt, size: tailAt + tail.length };
}

export async function runPdfHighlights({ ev, waitFor, click, page, check, shot }) {
  const f = pdfFixture();
  const pdf = Buffer.from(f.head + f.tail, "ascii").toString("base64");
  const prefix = "PDF 강조: ";
  await ev(`(async () => { const O = window.__odyssey, S = O.S;
    window.__pdfBlobs = new Map(); window.__pdfCreateUrl = URL.createObjectURL;
    URL.createObjectURL = (blob) => { const url = window.__pdfCreateUrl.call(URL, blob); window.__pdfBlobs.set(url, blob); return url; };
    const bytes = Uint8Array.from(atob(${JSON.stringify(pdf)}), (c) => c.charCodeAt(0));
    window.__pdfHash = async () => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", await S.vault.read("강조시험.pdf")))).map((n) => n.toString(16).padStart(2, "0")).join("");
    await S.vault.write("강조시험.pdf", bytes); await S.vault.writeText("강조시험.pdf 메모.md", ${JSON.stringify("# 옛 메모\n\n- [[강조시험.pdf#page=1]] 예전 메모\n")});
    window.__pdfBefore = await window.__pdfHash(); await O.refreshFiles(); await O.openFile("강조시험.pdf"); })()`);
  check(prefix + "글자층과 현재 쪽 canvas 하나", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .textLayer span')`) && await ev(`document.querySelectorAll('.fv-pdf-page canvas').length === 1`));
  // 실제 CDP 마우스 드래그로 글자를 고른다.
  const b = await ev(`(() => { const r = document.querySelector('.fv-pdf-page .textLayer span').getBoundingClientRect(); return {x:r.x,y:r.y,w:r.width,h:r.height}; })()`);
  await page("Input.dispatchMouseEvent", { type: "mousePressed", x: b.x + 1, y: b.y + b.h / 2, button: "left", buttons: 1, clickCount: 1 });
  await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: b.x + b.w - 1, y: b.y + b.h / 2, button: "left", buttons: 1 });
  await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: b.x + b.w - 1, y: b.y + b.h / 2, button: "left", buttons: 0, clickCount: 1 });
  check(prefix + "마우스 선택 → 4색 도구 띠", await waitFor(`document.querySelector('.fv-highlight-tools:not([hidden])') && document.querySelectorAll('.fv-highlight-tools [data-color]').length === 4`));
  await click('.fv-bar [aria-label="메모 칸 보이기·숨기기"]');
  // 메모 칸이 닫혀도 도구 띠는 PDF 영역 안에 남는다.
  check(prefix + "메모 칸 숨겨도 도구 띠 사용", await ev(`document.querySelector('.fv-memos').hidden && !document.querySelector('.fv-highlight-tools').hidden`));
  await click('.fv-highlight-tools [data-color="green"]');
  check(prefix + "초록 강조 저장·옛 메모 보존", await waitFor(`(async () => { const t = await window.__odyssey.S.vault.readText('강조시험.pdf 메모.md'); return t.includes('"color":"green"') && t.includes('예전 메모') && document.querySelector('.fv-highlight[data-color="green"]'); })()`));
  await shot("pdf-highlight.png");
  await ev(`window.__odyssey.openFile('환영해요.md')`);
  await ev(`window.__odyssey.openFile('강조시험.pdf')`);
  check(prefix + "다시 열면 저장한 강조 복원", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .fv-highlight[data-color="green"]')`));
  await click('.fv-bar [aria-label="PDF 확대"]');
  check(prefix + "확대 뒤 정규화 좌표 유지", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .fv-highlight')`) && await ev(`(async () => { const {parseHighlights} = await import('./js/pdfhighlights.js'); const t = await window.__odyssey.S.vault.readText('강조시험.pdf 메모.md'); const m = parseHighlights(t, '강조시험.pdf', 2)[0], p = document.querySelector('.fv-pdf-page').getBoundingClientRect(), b = document.querySelector('.fv-highlight').getBoundingClientRect(); return Math.abs((b.left-p.left)/p.width - m.rects[0][0]) < 0.002 && Math.abs(b.width/p.width-m.rects[0][2]) < 0.002; })()`));
  await click('.fv-bar [aria-label="다음 쪽"]');
  check(prefix + "회전된 다음 쪽도 글자층·canvas 하나", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .fv-pdf-page[data-page="2"] .textLayer span')`) && await ev(`document.querySelectorAll('.fv-pdf-page canvas').length === 1 && document.querySelector('.fv-pdf-page').clientWidth > document.querySelector('.fv-pdf-page').clientHeight`));
  // 회전된 글자층에서 실제 Range 사각형을 잡아 저장한다. 터치 선택 완료 때와 같은 이벤트 경로.
  await ev(`(() => { const el = document.querySelector('.fv-pdf-page .textLayer span'); const r = document.createRange(); r.selectNodeContents(el); const s = getSelection(); s.removeAllRanges(); s.addRange(r); el.dispatchEvent(new PointerEvent('pointerup', {bubbles:true,pointerType:'touch'})); })()`);
  check(prefix + "터치 선택 완료 경로 → 분홍 강조", await waitFor(`document.querySelector('.fv-highlight-tools:not([hidden])')`));
  await click('.fv-highlight-tools [data-color="pink"]');
  check(prefix + "회전된 쪽 강조 저장", await waitFor(`document.querySelector('.fv-highlight[data-color="pink"]')`));
  await click('.fv-bar [aria-label="앞 쪽"]');
  await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .fv-highlight[data-color="green"]')`);
  const hit = await ev(`(() => { const r = document.querySelector('.fv-highlight').getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  await page("Input.dispatchMouseEvent", { type: "mousePressed", ...hit, button: "left", buttons: 1, clickCount: 1 });
  await page("Input.dispatchMouseEvent", { type: "mouseReleased", ...hit, button: "left", buttons: 0, clickCount: 1 });
  check(prefix + "강조 누르기 → 지우기·메모로 이동", await waitFor(`!document.querySelector('.fv-highlight-tools').hidden && !document.querySelector('.fv-highlight-tools [aria-label="강조 지우기"]').disabled && ![...document.querySelectorAll('.fv-highlight-tools button')].find(b => b.textContent === '메모로 이동').hidden`));
  await click('.fv-highlight-tools [aria-label="강조 지우기"]');
  check(prefix + "지우기 → 현재 쪽 강조만 제거", await waitFor(`(async () => { const t = await window.__odyssey.S.vault.readText('강조시험.pdf 메모.md'); return !t.includes('"color":"green"') && t.includes('"color":"pink"') && t.includes('예전 메모') && !document.querySelector('.fv-highlight'); })()`));
  await ev(`window.__odyssey.openFile('환영해요.md')`); await ev(`window.__odyssey.openFile('강조시험.pdf')`);
  check(prefix + "지운 뒤 다시 열어도 없음·원본 SHA-256 동일", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"]')`) && await ev(`(async () => !document.querySelector('.fv-highlight') && await window.__pdfHash() === window.__pdfBefore)()`));
  check(prefix + "웹 CSP에 맞는 원본 내려받기·iframe 없음", await ev(`(() => { const a = document.querySelector('.fv-bar a[download]'); return a?.download === '강조시험.pdf' && a.href.startsWith('blob:') && !document.querySelector('iframe.fv-pdf'); })()`));
  check(prefix + "내려받는 원본 SHA-256 동일·강조 보기 유지", await ev(`(async () => { const a = document.querySelector('.fv-bar a[download]'), bytes = await window.__pdfBlobs.get(a.href).arrayBuffer(); const hash = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))).map(n => n.toString(16).padStart(2, '0')).join(''); return hash === window.__pdfBefore && !!document.querySelector('.fv-pdf-stage[data-ready="true"] .textLayer span'); })()`));
  await ev(`URL.createObjectURL = window.__pdfCreateUrl; window.__pdfBlobs.clear()`);

  const big = pdfFixture(600 * 1024 ** 2);
  await ev(`(async () => { const {pdfView} = await import('./js/fileview.js'); const f = ${JSON.stringify(big)}, enc = new TextEncoder(), head = enc.encode(f.head), tail = enc.encode(f.tail); window.__rangeReads = [];
    window.__rangeView = pdfView({path:'큰합성.pdf', size:f.size, page:2, setPage() {}, readRange:async (begin,end) => { window.__rangeReads.push([begin,end]); const b = new Uint8Array(end-begin).fill(32); for(const [at,part] of [[0,head],[f.tailAt,tail]]) { const a=Math.max(begin,at),z=Math.min(end,at+part.length); if(z>a) b.set(part.subarray(a-at,z-at),a-begin); } return b; }, memos:{link:'큰합성.pdf', read:async()=>'', write:async()=>{}, open(){}}});
    const host = document.createElement('div'); host.id='pdf-range-test'; Object.assign(host.style,{position:'fixed',inset:'100px 100px',display:'flex',zIndex:'9999'}); host.append(window.__rangeView.el); document.body.append(host); })()`);
  check(prefix + "600MB 가상 PDF도 조각 읽기로 2쪽 표시", await waitFor(`document.querySelector('#pdf-range-test .fv-pdf-stage[data-ready="true"] .textLayer span')`, 15000));
  const reads = await ev(`window.__rangeReads`);
  check(prefix + "600MB 중 읽은 양 5MB 미만·현재 쪽 하나", reads.length > 1 && reads.reduce((n, [a, b]) => n + b - a, 0) < 5 * 1024 ** 2 && await ev(`document.querySelectorAll('#pdf-range-test canvas').length === 1`), JSON.stringify(reads));
  console.log(prefix + "600MB 읽기 실측 " + JSON.stringify({ reads, bytes: reads.reduce((n, [a, b]) => n + b - a, 0) }));
  await ev(`window.__rangeView.destroy(); document.querySelector('#pdf-range-test').remove()`);
}
