// 사용자 2026-10-25 "옵시디언처럼 pdf나 다른 파일이 보였으면" "그보다 뛰어나야" "편집도 가능한 정도":
// 파일 종류·아이콘 · 글 디코딩(BOM·UTF-8 아님) · csv 읽기/쓰기 왕복 · 표 되돌리기 · PDF 쪽 링크·메모 노트 · 그림 좌표·앞뒤·저장 형식 ·
// 실행 파일 막음(JS·Rust 같은 목록) · CSP(blob: 틀·재생기만 더함) · ![[파일]] 끼움 자리 · 앱 연결
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} }; // ui.js 가 불러올 때 문서·창 이벤트를 건다 — 순수 함수만 시험
globalThis.window ??= { addEventListener() {} };
const F = await import(web("fileview.js"));
const H = await import(web("pdfhighlights.js"));
const { pdfRangeTransport } = await import(web("pdfrange.js"));
const { makeResolver } = await import(web("links.js"));
const { renderMarkdown } = await import(web("markdown.js"));
const { cardOf } = await import(web("blocks/notion.js"));
const read = (rel) => readFileSync(new URL("../../" + rel, import.meta.url), "utf8").replace(/\r\n/g, "\n");

// ---------- 종류 ----------
test("fileKind: 형식별 종류(대소문자 무시), 모르는 것·확장자 없음은 other", () => {
  const want = { "a.md": "note", "b.canvas": "canvas", "c.PNG": "image", "d.svg": "image", "e.pdf": "pdf", "f.mp3": "audio", "g.flac": "audio", "h.mp4": "video",
    "i.webm": "video", "j.csv": "csv", "k.tsv": "csv", "l.txt": "text", "m.json": "text", "n.py": "text", "o.rs": "text", "p.zip": "other", "LICENSE": "other", "q.docx": "other" };
  for (const [p, k] of Object.entries(want)) assert.equal(F.fileKind("폴더/" + p), k, p);
});
test("fileIcon: 형식별 아이콘 이름, 묶음 파일은 따로", () => {
  assert.equal(F.fileIcon("a.pdf"), "f-pdf");
  assert.equal(F.fileIcon("a.mp3"), "f-audio");
  assert.equal(F.fileIcon("a.csv"), "f-table");
  assert.equal(F.fileIcon("a.zip"), "f-other");
  assert.equal(F.fileIcon("a.xyz"), "file");
  assert.equal(F.fileIcon("a.md"), "note");
  const ui = read("web/js/ui.js");
  for (const n of ["f-pdf", "f-audio", "f-video", "f-image", "f-code", "f-table", "f-other", "rot-l", "rot-r", "flip", "crop", "zoom-in", "zoom-out", "fit", "open-ext", "reveal-ext", "memo", "prev"])
    assert.match(ui, new RegExp(`(?:"${n}"|[ {,]${n}): "`), n);
  const icons = read("web/vendor/lucide/icons.js");
  for (const n of ["file-type", "file-music", "file-video-camera", "file-code", "file-spreadsheet", "rotate-ccw", "crop", "zoom-in", "external-link", "sticky-note", "chevron-left"])
    assert.match(icons, new RegExp(`"${n}":`), n);
});
test("mimeOf: PDF·소리·영상·그림", () => {
  assert.equal(F.mimeOf("a.pdf"), "application/pdf");
  assert.equal(F.mimeOf("a.mp3"), "audio/mpeg");
  assert.equal(F.mimeOf("a.mp4"), "video/mp4");
  assert.equal(F.mimeOf("a.jpg"), "image/jpeg");
  assert.equal(F.mimeOf("a.svg"), "image/svg+xml");
  assert.equal(F.mimeOf("a.bin"), "application/octet-stream");
});

// ---------- 글 디코딩 ----------
test("decodeText: BOM 은 빼고 표시, UTF-8 아닌 바이트(CP949 '한')는 bad", () => {
  const withBom = F.decodeText(new Uint8Array([0xef, 0xbb, 0xbf, 0x61, 0x2c, 0x62]));
  assert.deepEqual(withBom, { text: "a,b", bom: true, bad: false });
  assert.deepEqual(F.decodeText(new TextEncoder().encode("가,나")), { text: "가,나", bom: false, bad: false });
  const cp949 = F.decodeText(new Uint8Array([0xc7, 0xd1, 0x2c, 0x31]));
  assert.equal(cp949.bad, true);
});

// ---------- csv ----------
test("parseCsv/toCsv: 따옴표 안 쉼표·줄바꿈·\"\" 왕복, 줄 끝(\\r\\n)·끝 줄바꿈 지킴", () => {
  const src = 'a,b,c\r\n"x, y","줄\r\n바꿈","그가 ""안녕"" 했다"\r\n1,,3\r\n';
  const rows = F.parseCsv(src, ",");
  assert.deepEqual(rows, [["a", "b", "c"], ["x, y", "줄\r\n바꿈", '그가 "안녕" 했다'], ["1", "", "3"]]);
  assert.equal(F.toCsv(rows, ",", F.csvMeta(src)), src);
  const noTrail = "a,b\n1,2";
  assert.equal(F.toCsv(F.parseCsv(noTrail), ",", F.csvMeta(noTrail)), noTrail);
});
test("parseCsv: 길이가 다른 줄·빈 칸 따옴표·끝 빈 칸 그대로", () => {
  assert.deepEqual(F.parseCsv('a\n1,2,3\n"",x,\n'), [["a"], ["1", "2", "3"], ["", "x", ""]]);
  assert.deepEqual(F.parseCsv(""), []);
});
test("csvDelim: tsv 는 탭, 세미콜론이 더 많으면 ;", () => {
  assert.equal(F.csvDelim("a.tsv", "a,b"), "\t");
  assert.equal(F.csvDelim("a.csv", "a;b;c\n1;2;3"), ";");
  assert.equal(F.csvDelim("a.csv", "a,b;c"), ",");
  assert.deepEqual(F.parseCsv("a\tb\n1\t2", "\t"), [["a", "b"], ["1", "2"]]);
});
test("TextHistory: 되돌리기·다시, 같은 판은 안 쌓음, 되돌린 뒤 새 판이면 앞쪽 버림", () => {
  const hh = new F.TextHistory("a");
  hh.push("b"); hh.push("b"); hh.push("c");
  assert.equal(hh.undo(), "b");
  assert.equal(hh.undo(), "a");
  assert.equal(hh.undo(), "a");
  assert.equal(hh.redo(), "b");
  hh.push("z");
  assert.equal(hh.redo(), "z");
  assert.deepEqual(hh.list, ["a", "b", "z"]);
});

// ---------- PDF ----------
test("pdfRef: page·height(옵시디언 #page=3&height=400 꼴), 엉뚱한 값은 0", () => {
  assert.deepEqual(F.pdfRef("page=3&height=400"), { page: 3, height: 400 });
  assert.deepEqual(F.pdfRef("page=12"), { page: 12, height: 0 });
  assert.deepEqual(F.pdfRef("제목"), { page: 0, height: 0 });
  assert.deepEqual(F.pdfRef(undefined), { page: 0, height: 0 });
});
test("PDF 메모 노트: 이름이 PDF 와 달라 [[책.pdf]] 는 PDF 로 풀림, 메모 더하기·읽기(쪽 순)·지우기", () => {
  assert.equal(F.memoPath("자료/책.pdf"), "자료/책.pdf 메모.md");
  const r = makeResolver(["자료/책.pdf", "자료/책.pdf 메모.md", "남.pdf"]);
  assert.equal(r.resolve("책.pdf", "x.md"), "자료/책.pdf");
  let t = F.addMemo("", "책.pdf", 5, "결론\n요약");
  assert.equal(t, "# 책.pdf 메모\n\n- [[책.pdf#page=5]] 결론 요약\n");
  t = F.addMemo(t, "책.pdf", 2, "서론");
  t += "- [[남.pdf#page=1]] 다른 파일\n- 그냥 줄\n";
  const ms = F.parseMemos(t, "자료/책.pdf");
  assert.deepEqual(ms.map((m) => [m.page, m.text]), [[2, "서론"], [5, "결론 요약"]]);
  const t2 = F.removeLine(t, ms[0].line);
  assert.deepEqual(F.parseMemos(t2, "자료/책.pdf").map((m) => m.page), [5]);
  assert.match(t2, /남\.pdf#page=1/);
  assert.equal(F.addMemo("x", "책.pdf", 0, "a").trim().split("\n").pop(), "- [[책.pdf#page=1]] a"); // 쪽은 1 이상
});

// ---------- 그림 ----------
test("fitScale: 큰 그림은 줄이고 작은 그림은 그대로(1)", () => {
  assert.equal(F.fitScale(2000, 1000, 1000, 1000), 0.5);
  assert.equal(F.fitScale(100, 100, 1000, 1000), 1);
  assert.equal(F.fitScale(0, 0, 100, 100), 1);
});
test("zoomAt: 고정점 아래 그림 위치가 그대로", () => {
  const v = { s: 0.5, x: 10, y: 20 };
  const n = F.zoomAt(v, 2, 110, 70);
  assert.equal(n.s, 1);
  assert.equal((110 - v.x) / v.s, (110 - n.x) / n.s);
  assert.equal((70 - v.y) / v.s, (70 - n.y) / n.s);
  assert.equal(F.zoomAt({ s: 30, x: 0, y: 0 }, 10, 0, 0).s, 32); // 상한
});
test("toSrcRect: 상자 좌표 → 그림 픽셀(거꾸로 끌어도), 그림 밖은 잘림, 너무 작으면 null", () => {
  const v = { s: 0.5, x: 100, y: 50 };
  assert.deepEqual(F.toSrcRect({ x: 150, y: 100, w: 50, h: 25 }, v, 1000, 800), { x: 100, y: 100, w: 100, h: 50 });
  assert.deepEqual(F.toSrcRect({ x: 200, y: 125, w: -50, h: -25 }, v, 1000, 800), { x: 100, y: 100, w: 100, h: 50 });
  assert.deepEqual(F.toSrcRect({ x: 0, y: 0, w: 2000, h: 2000 }, v, 1000, 800), { x: 0, y: 0, w: 1000, h: 800 });
  assert.equal(F.toSrcRect({ x: 150, y: 100, w: 0.4, h: 30 }, v, 1000, 800), null);
});
test("imageNeighbors: 같은 폴더 그림만, 이름순, 끝에서 돌아감, 하나뿐이면 null", () => {
  const ps = ["사진/b.png", "사진/a.jpg", "사진/c.webp", "사진/메모.md", "다른/z.png", "사진/속/d.png"];
  assert.deepEqual(F.imageNeighbors(ps, "사진/a.jpg"), { prev: "사진/c.webp", next: "사진/b.png", index: 0, count: 3 });
  assert.deepEqual(F.imageNeighbors(ps, "다른/z.png"), { prev: null, next: null, index: 0, count: 1 });
});
test("editFormat·editedName: gif·svg 편집 안 함, bmp·avif 는 png 사본만, 사본 이름", () => {
  assert.equal(F.editFormat("a.gif"), null);
  assert.equal(F.editFormat("a.svg"), null);
  assert.deepEqual(F.editFormat("a.JPG"), { mime: "image/jpeg", ext: "jpg", overwrite: true });
  assert.deepEqual(F.editFormat("a.png"), { mime: "image/png", ext: "png", overwrite: true });
  assert.deepEqual(F.editFormat("a.bmp"), { mime: "image/png", ext: "png", overwrite: false });
  assert.equal(F.editedName("사진/여름.jpg"), "사진/여름 편집.jpg");
  assert.equal(F.editedName("여름.bmp", "png"), "여름 편집.png");
});

// ---------- 안전 ----------
test("실행 파일 막음: JS RUNNABLE 과 Rust RUNNABLE 이 같은 목록, py·exe·lnk 포함, pdf 는 아님", () => {
  const rs = read("crates/ergo-note-plugin/src/vault_cmd.rs") + read("crates/ergo-note-plugin/src/lib.rs"); // 볼트 명령은 노트 플러그인 crate(R0714)
  const m = /const RUNNABLE: \[&str; (\d+)\] = \[([\s\S]*?)\];/.exec(rs);
  assert.ok(m, "Rust RUNNABLE");
  const list = [...m[2].matchAll(/"([^"]+)"/g)].map((x) => x[1]);
  assert.equal(list.length, Number(m[1]));
  assert.deepEqual([...F.RUNNABLE].sort(), [...list].sort());
  for (const e of ["exe", "lnk", "py", "ps1", "bat"]) assert.ok(F.RUNNABLE.has(e), e);
  assert.ok(!F.RUNNABLE.has("pdf"));
  assert.match(rs, /fn vault_open_path\(/);
  assert.match(rs, /vault_file\(&app, &root, &path\)/);
  assert.match(rs, /Component::Normal/);
  assert.match(rs, /real\.starts_with\(&base\)/);
  assert.match(rs, /vault_read_texts,\n\s+vault_cmd::vault_open_path,/);
});
test("CSP: blob: 틀(PDF)·blob: 재생기만 더함(설치형은 큰 파일 asset.localhost 도, R0453), 플러그인(object)·바깥 주소는 그대로 막음", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json")).app.security.csp;
  const meta = /Content-Security-Policy" content="([^"]+)"/.exec(read("web/index.html"))[1];
  assert.match(conf, /frame-src blob: http:\/\/asset\.localhost ergohtml: http:\/\/ergohtml\.localhost;/); // R0690: .html 그려 보기 틀 — 전용 주소 한 항목만 더함
  assert.match(conf, /media-src 'self' blob: http:\/\/asset\.localhost;/);
  // R0461: 두 정책이 함께 걸려 메타가 막으면 설치판도 막힌다 — IPC 전용 통로(막히면 postMessage(JSON)로 떨어져 50 MB 가 수 초)·큰 영상·PDF asset 주소. 그래서 둘을 똑같이 둔다
  assert.equal(meta, conf);
  assert.match(meta, /connect-src 'self' ipc: http:\/\/ipc\.localhost;/);
  for (const csp of [conf, meta]) {
    assert.match(csp, /object-src 'none'/);
    assert.match(csp, /script-src 'self' 'wasm-unsafe-eval';/); // R0625: Rust 핵심(WASM) 컴파일만 허용 — JS eval('unsafe-eval')은 계속 막음
    assert.doesNotMatch(csp.replace("'wasm-unsafe-eval'", ""), /unsafe|\*|asset:|https?:\/\/(?!ipc\.localhost|asset\.localhost[ ;]|ergohtml\.localhost;)/);
  }
  assert.match(read("web/index.html"), /href="css\/fileview\.css"/);
  assert.match(read("web/css/fileview.css"), /\.fv-bar \[hidden\] \{ display: none; \}/); // 화면 시험에서 '자르기 적용'이 늘 보이던 것
  assert.doesNotMatch(read("web/css/fileview.css"), /backdrop-filter/); // 새로 뜨는 창 없음 — 흐림 규칙 대상 그대로
});

// ---------- 끼움 ----------
test("![[책.pdf#page=3]] 한 줄 → 파일 카드 + data-file-embed(쪽 포함), {.file} 표시면 카드만", () => {
  const html = (t) => renderMarkdown(t, { resolve: (x) => (x ? "자료/" + x.split("#")[0] : null) }).html;
  assert.deepEqual({ ...cardOf("![[책.pdf#page=3]]"), marks: undefined }, { type: "file", target: "책.pdf", sub: "page=3", title: "책.pdf", marks: undefined });
  assert.match(html("![[책.pdf#page=3]]"), /data-file-embed="책\.pdf#page=3"/);
  assert.match(html("![[노래.mp3]]"), /data-file-embed="노래\.mp3"/);
  assert.doesNotMatch(html("![[책.pdf]] {.file}"), /data-file-embed/);
  assert.match(html("글 사이 ![[책.pdf#page=2]] 끼움"), /class="embed-note"[^>]*data-embed="책\.pdf#page=2"/);
});

// ---------- 앱 연결(원문 검사) ----------
test("앱 연결: 파일 탭·PDF 쪽 링크·끼움·나눈 칸 표 맞추기·BOM 저장·UTF-8 아님 저장 막음·livePreview 고리", () => {
  const app = read("web/js/app.js") + read("web/js/docdisk.js"); // 저장 구역은 볼트 세션(docdisk.js)으로 옮겼다
  assert.match(app, /async function fileTabView\(t, host\)/);
  assert.match(app, /\(await fileTabView\(t, host\)\) !== "text"/);
  assert.match(app, /if \(fileKind\(p\) === "pdf"\) \{ \/\/ \[\[책\.pdf#page=3\]\]/);
  assert.match(app, /querySelectorAll\("\[data-file-embed\], \.embed-note\[data-embed\]"\)/);
  assert.match(app, /fileEmbed: \(el, href, fromPath\)/);
  assert.match(app, /\(!d \|\| !d\.dirty \|\| d\.bad( \|\| d\.hold)?\) \? false/);
  assert.match(app, /writeText\(path, d\.bom \? "\\uFEFF" \+ text : text\)/);
  assert.match(app, /livePreview: t\.mode === "raw" \|\| !md \? false/);
  assert.match(app, /if \(v\.file\) v\.file\.destroy\(\);/);
  const panes = read("web/js/panes/panes.js");
  assert.match(panes, /v\.editor \|\| v\.sheet/);
  assert.match(panes, /\["editor", "graph", "canvas", "db", "file"\]/);
  assert.match(read("web/js/blocks/livepreview.js"), /host\.fileEmbed\(body,/);
  assert.match(read("web/js/vault-tauri.js"), /noteInvoke\("vault_open_path", \{ root: this\.root, path: normPath\(path\), reveal: !!reveal \}, T\)/);
});

const mark = { page: 2, color: "yellow", text: "골라 둔 글자", rects: [[0.1, 0.2, 0.3, 0.04], [0.1, 0.25, 0.2, 0.04]] };
test("PDF 조각 읽기: 600MB 길이도 요청한 바이트만, 순서 보존·닫힌 뒤 응답 차단", async () => {
  const reads = [], received = [], errors = [];
  class Base { constructor(size, bytes, done) { this.size = size; assert.equal(bytes.length, 0); assert.equal(done, true); } onDataRange(begin, bytes) { received.push([begin, bytes.length]); } }
  const t = pdfRangeTransport(Base, 600 * 1024 ** 2, async (begin, end) => { reads.push([begin, end]); return new Uint8Array(end - begin); }, (e) => errors.push(e));
  t.requestDataRange(0, 65536); t.requestDataRange(600 * 1024 ** 2 - 65536, 600 * 1024 ** 2);
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(t.size, 600 * 1024 ** 2); assert.equal(reads.length, 2); assert.equal(received.length, 2); assert.equal(errors.length, 0);
  let release;
  const closed = pdfRangeTransport(Base, 99, () => new Promise((r) => { release = r; }), (e) => errors.push(e));
  closed.requestDataRange(0, 20); await Promise.resolve(); closed.abort(); release(new Uint8Array(20));
  await new Promise((r) => setTimeout(r, 0)); assert.equal(received.length, 2);
});
test("PDF 조각 읽기: 파일 짧아짐·범위 밖은 실패 한 번, 이후 읽기 중단", async () => {
  class Base { onDataRange() { assert.fail("잘못된 조각 전달 금지"); } }
  for (const [begin, end] of [[0, 30], [-1, 9], [10, 101]]) {
    const errors = [];
    const t = pdfRangeTransport(Base, 100, async () => new Uint8Array(2), (e) => errors.push(e));
    t.requestDataRange(begin, end); t.requestDataRange(0, 1);
    await new Promise((r) => setTimeout(r, 0)); assert.equal(errors.length, 1);
  }
});
test("PDF 강조: 빈 메모·정상 왕복, 사람이 읽는 색·글·쪽 링크와 정규화 좌표", () => {
  assert.deepEqual(H.parseHighlights(null, "책.pdf", 3), []);
  const text = H.writeHighlight("", "책.pdf", mark, 3);
  assert.match(text, /\[\[책.pdf#page=2\]\] 강조\(노랑\) “골라 둔 글자”/);
  const [item] = H.parseHighlights(text, "자료/책.pdf", 3);
  assert.deepEqual({ page: item.page, color: item.color, text: item.text, rects: item.rects }, mark);
  assert.equal(F.parseMemos(text, "책.pdf")[0].page, 2);
});
test("PDF 강조: 옛 메모·다른 PDF·CRLF·끝 빈 줄을 그대로 보존", () => {
  const old = "# 사람 메모\r\n\r\n- [[책.pdf#page=1]] 예전 메모\r\n- [[남.pdf#page=2]] 다른 메모\r\n\r\n";
  const next = H.writeHighlight(old, "책.pdf", mark, 3);
  assert.ok(next.startsWith(old));
  assert.equal(F.parseMemos(next, "책.pdf").length, 2);
  assert.equal(H.parseHighlights(next, "남.pdf", 3).length, 0);
  const [item] = H.parseHighlights(next, "책.pdf", 3);
  assert.equal(H.eraseHighlight(next, "책.pdf", item.key), old);
});
test("PDF 강조: 이름만 같은 다른 폴더 PDF 의 강조는 읽기·지우기·덮어쓰기에서 건드리지 않음(짧은 링크는 그대로 읽음)", () => {
  const a = H.writeHighlight("", "A/book.pdf", mark, 3);
  assert.equal(H.parseHighlights(H.eraseHighlight(a, "B/book.pdf", H.highlightKey(H.validHighlight(mark))), "A/book.pdf").length, 1);
  assert.equal(H.parseHighlights(a, "B/book.pdf").length, 0);
  const both = H.writeHighlight(a, "B/book.pdf", { ...mark, color: "pink" }, 3);
  assert.deepEqual([H.parseHighlights(both, "A/book.pdf")[0].color, H.parseHighlights(both, "B/book.pdf")[0].color], ["yellow", "pink"]);
  assert.equal(H.parseHighlights(a, "x/A/book.pdf").length, 1, "가장 짧은 링크(경로 끝부분)는 같은 PDF");
  assert.equal(H.parseHighlights(H.writeHighlight("", "book.pdf", mark, 3), "A/book.pdf").length, 1, "이름만 쓴 옛 링크도 읽음");
  assert.equal(F.parseMemos("- [[A/book.pdf#page=1]] 가\n- [[B/book.pdf#page=2]] 나", "B/book.pdf").length, 1);
});
test("PDF 강조: 같은 자리 두 번은 한 줄,다시 칠하기·위치 반올림·사각형 순서", () => {
  const first = H.writeHighlight("", "책.pdf", mark, 3);
  assert.equal(H.writeHighlight(first, "책.pdf", mark, 3), first);
  const next = H.writeHighlight(first, "책.pdf", { ...mark, color: "pink", rects: [...mark.rects].reverse() }, 3);
  assert.equal(H.parseHighlights(next, "책.pdf", 3).length, 1);
  assert.equal(H.parseHighlights(next, "책.pdf", 3)[0].color, "pink");
  assert.equal(H.validHighlight({ ...mark, rects: [[0.10000001, 0.2, 0.3, 0.04]] }).rects[0][0], 0.1);
  const duplicate = first + first.split("\n").find((x) => x.startsWith("- [[")) + "\n";
  assert.equal(H.parseHighlights(H.writeHighlight(duplicate, "책.pdf", mark, 3), "책.pdf", 3).length, 1);
  assert.equal(H.parseHighlights(H.eraseHighlight(duplicate, "책.pdf", H.parseHighlights(first, "책.pdf")[0].key), "책.pdf").length, 0);
});
test("PDF 강조: 쪽 범위·잘못된 좌표·색·빈 발췌·버전·수동 편집 거부", () => {
  for (const change of [{ page: 0 }, { page: -1 }, { page: 1.5 }, { page: 4 }, { color: "red" }, { color: "toString" }, { text: " \n " },
    { rects: [] }, { rects: [[-0.1, 0, 0.3, 0.1]] }, { rects: [[-0.000001, 0, 0.3, 0.1]] }, { rects: [[0.9, 0, 0.3, 0.1]] }, { rects: [[0, 0, NaN, 1]] }, { rects: [[0, 0, 0, 1]] }]) {
    assert.equal(H.writeHighlight("옛 메모", "책.pdf", { ...mark, ...change }, 3), "옛 메모", JSON.stringify(change));
  }
  const text = H.writeHighlight("", "책.pdf", mark, 3);
  assert.deepEqual(H.parseHighlights(text, "책.pdf", 1), []);
  assert.deepEqual(H.parseHighlights(text.replace('"v":1', '"v":9'), "책.pdf", 3), []);
  assert.deepEqual(H.parseHighlights(text.replace('"v":1', '"v":!'), "책.pdf", 3), []);
});
test("PDF 강조: 지우기는 위치로, 옆 메모가 늘어도 보존·없는 강조는 그대로", () => {
  let text = H.writeHighlight("", "책.pdf", mark, 3);
  text = H.writeHighlight(text, "책.pdf", { ...mark, page: 3, color: "blue" }, 3);
  const key = H.parseHighlights(text, "책.pdf", 3)[0].key;
  text = "새 메모\n" + text;
  assert.equal(H.eraseHighlight(text, "남.pdf", key), text);
  const erased = H.eraseHighlight(text, "책.pdf", key);
  assert.ok(erased.startsWith("새 메모\n"));
  assert.deepEqual(H.parseHighlights(erased, "책.pdf", 3).map((x) => x.page), [3]);
  assert.equal(H.eraseHighlight(erased, "책.pdf", key), erased);
});
test("PDF 강조: 줄바꿈·댓글 닫기·마크다운 발췌도 한 줄로 왕복", () => {
  const text = H.writeHighlight("", "책.pdf", { ...mark, text: "줄\n바꿈 --> <script> [[링크]] *글*" }, 3);
  assert.equal(H.parseHighlights(text, "책.pdf", 3)[0].text, "줄 바꿈 --> <script> [[링크]] *글*");
  assert.equal(text.split("\n").filter((x) => x.includes("odyssey-pdf-highlight")).length, 1);
  assert.equal(H.writeHighlight("원래", "틀린#이름.pdf", mark), "원래");
});

await run();
