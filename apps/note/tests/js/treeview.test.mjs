// 나무 보기(R0457 3): 목록·자세히·큰 아이콘 — 화면 없이 작은 가짜 DOM 으로 renderPageTree 가 만드는 줄만 본다(화면 시험은 따로).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.dataset = {}; this.className = ""; this.textContent = ""; }
  get classList() {
    const el = this;
    return { add: (c) => { el.className = (el.className + " " + c).trim(); }, remove: () => {}, contains: (c) => el.className.split(" ").includes(c) };
  }
  setAttribute(k, v) { this.attrs[k] = v; }
  getAttribute(k) { return this.attrs[k]; }
  append(...c) { this.children.push(...c); }
  replaceChildren(...c) { this.children = c; }
  addEventListener() {}
  querySelector() { return null; }
  remove() {}
  all() { return [this, ...this.children.flatMap((c) => (c instanceof El ? c.all() : []))]; }
  find(cls) { return this.all().filter((e) => e.className.split(" ").includes(cls)); }
}
globalThis.document ??= { addEventListener() {}, createElement: (t) => new El(t), createElementNS: (_, t) => new El(t), createTextNode: (s) => s };
globalThis.window ??= { addEventListener() {} };
globalThis.Node ??= El;
const { setPagesHost } = await import(web("pages/host.js"));
const { renderPageTree, TREE_VIEWS } = await import(web("pages/views.js"));
const { fmtBytes } = await import(web("ui.js"));

const FILES = ["노트.md", "그림.png", "큰그림.jpg", "폴더/안.md"];
const INFO = { "노트.md": { mtime: Date.UTC(2026, 9, 26, 1, 2), size: 1500 }, "그림.png": { mtime: 1, size: 10 }, "큰그림.jpg": { mtime: 1, size: 3 * 1024 * 1024 }, "폴더/안.md": { mtime: 1, size: 5 } };
setPagesHost({ files: () => FILES, folders: () => ["폴더"], hidden: () => false, favorites: () => [], hasFile: () => true, noteText: () => "" });
const base = { isOpen: () => true, onToggle() {}, onOpen() {}, onAdd() {}, onMore() {}, fileInfo: (p) => INFO[p] };
const rows = (tree) => tree.find("page-row");
const byPath = (tree, p) => rows(tree).find((r) => r.dataset.path === p);

test("보기 셋: 목록·자세히·큰 아이콘", () => {
  assert.deepEqual(TREE_VIEWS.map(([k]) => k), ["list", "details", "icons"]);
});

test("목록(기본·모르는 값): 열·미리보기 없음, 나무 구조 그대로", () => {
  for (const view of [undefined, "list", "엉뚱한"]) {
    const t = renderPageTree({ ...base, view, thumbUrl: () => "blob:x" });
    assert.equal(t.className, "page-tree", String(view));
    assert.equal(t.find("col-mtime").length, 0);
    assert.equal(t.find("thumb").length, 0);
    assert.equal(rows(t).length, 5); // 노트·그림·큰그림·폴더·폴더/안
  }
});

test("자세히: 파일 줄마다 고친 시각·크기, 폴더는 빈 칸", () => {
  const t = renderPageTree({ ...base, view: "details" });
  assert.equal(t.className, "page-tree view-details");
  const r = byPath(t, "노트.md");
  assert.match(r.find("col-mtime")[0].textContent, /^2026-10-26 \d\d:02$/);
  assert.equal(r.find("col-size")[0].textContent, fmtBytes(1500));
  const f = rows(t).find((x) => x.dataset.kind === "folder");
  assert.equal(f.find("col-mtime")[0].textContent, "");
  assert.equal(f.find("col-size")[0].textContent, "");
});

test("큰 아이콘: 작은 그림만 미리보기(큰 그림·노트는 아이콘), 고르기·끌기 속성 그대로", async () => {
  const asked = [];
  const t = renderPageTree({ ...base, view: "icons", thumbUrl: (p) => { asked.push(p); return Promise.resolve("blob:" + p); } });
  assert.equal(t.className, "page-tree view-icons");
  await new Promise((r) => setTimeout(r, 0));
  assert.deepEqual(asked, ["그림.png"]);
  const ico = byPath(t, "그림.png").find("page-ico")[0];
  assert.ok(ico.classList.contains("thumb"));
  assert.equal(ico.children[0].tag, "img");
  assert.equal(ico.children[0].attrs.src, "blob:그림.png");
  assert.equal(byPath(t, "큰그림.jpg").find("thumb").length, 0);
  assert.equal(byPath(t, "그림.png").attrs.draggable, "true");
  assert.equal(byPath(t, "그림.png").attrs.role, "treeitem");
});

test("큰 아이콘: 미리보기를 못 받으면 형식 아이콘 그대로", async () => {
  const t = renderPageTree({ ...base, view: "icons", thumbUrl: () => Promise.resolve(null) });
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(t.find("thumb").length, 0);
});

await run();
