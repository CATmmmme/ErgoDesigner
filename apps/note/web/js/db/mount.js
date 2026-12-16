// 앱 연결(2차 B): 읽기 화면·편집기 위젯이 ```odb·```odyssey-button 펜스 자리에 DB 보기·템플릿 단추를 붙인다.
// 노트 글은 textContent 로만 넣는다(views.js 와 같음). 자리는 renderMarkdown 이 만든 것(nonce 일치)만 쓴다.
// 3차 C: 인라인 ```odb 에도 도구 줄(거르기·정렬·묶기·찾기·새로, 보기 종류, 열 끌기·폭) — 바꾸면 펜스 YAML 을 고쳐 저장한다.
//        폴더 DB 전체 페이지(folderpage.js)를 여는 openFolderDb(path)·새 DB(newFolderDb) 도 여기서 내보낸다.
import { isImeKeyEvent } from "../ime.js";
import { mountOdb, renderView } from "./views.js";
import { parseDBSpec, stringifyDBSpec, extractOdbBlocks } from "./dbspec.js";
import { parseButtonSpec } from "../notebutton.js";
import { renderToolbar } from "./toolbar.js";
import { attachHeader, moveColumn, mountFolderPage, createFolderDb } from "./folderpage.js";
import { configPath, parseConfig, schemaOf, CONFIG_NAME } from "./dbconfig.js";
import { computeRows } from "./props.js";
import { normalizeNotes } from "./query.js";
import { registerFolderDb } from "../pages/host.js";
import { rowActions } from "./rowui.js";
import { mountCalc } from "../blocks/calcview.js"; // 4차 계산식 자리(같은 nonce)
import { propColumns } from "../props/odbcols.js"; // 속성 열·칸 편집(사용자 2026-10-24)
import { errText } from "../errtext.js";
/** 인라인 DB 의 고른 행·초점: 순서를 펜스에 쓰면 보기가 새로 붙으므로 블록 자리(opts.stateKey)·보기 종류마다 여기 둔다 */
const inlineRowState = new Map();

/** 앱이 넘기는 고리: getNotes() → Map(path → {text, parsed}), onEdit(path, prop, next, previous) → Promise,
 *  onOpen(path), resolveCover(value, notePath) → blob: 주소|null, runButton(spec, fromPath), pathOf(el) → 노트 경로
 *  3차 C: readText(path)·writeText(path, text)(설정 파일)·writeNote(path, text)(노트 통째)·createNote(dir, name, text) → path·
 *  hasFile(path)·fileMeta(path) → {mtime}·resolve(target, from) → path·folders() → [폴더]·mkdir(path)·openFull(path)·
 *  createBodyEditor(el, {text, path, onChange}) → {destroy}·showFolderDb(folder)(탭 열기)·askText(title, label, value) → 글|null */
let host = null;
const live = new Set(); // {handle, el}

export function setDbHost(h) { host = h; }
/** 볼트를 바꿀 때: 고른 행·초점은 옛 볼트 경로 — 새 볼트의 같은 이름 행을 일괄 작업 대상으로 잡지 않게 */
export function forgetDbRows() { inlineRowState.clear(); }
export { CONFIG_NAME };

/** 폴더가 DB 인가(설정 파일이 있나) — 왼쪽 나무가 아이콘을 고를 때 */
export function isFolderDb(folder) { return !!host?.hasFile?.(configPath(String(folder ?? ""))); }
/** 폴더를 DB 전체 페이지로 연다(설정 파일이 없으면 머리말에서 짐작해 만든다) */
export function openFolderDb(folder) {
  if (!host?.showFolderDb) throw new Error("DB 페이지를 열 앱이 아직 준비되지 않았어요.");
  return host.showFolderDb(String(folder ?? "").replace(/\\/g, "/").replace(/^\/+|\/+$/g, ""));
}
/** 새 DB: parent 아래 새 폴더 + 설정 파일, 그리고 연다. 이름을 안 주면 묻는다. */
export async function newFolderDb(parent = "", name) {
  if (!host) throw new Error("앱이 아직 준비되지 않았어요.");
  const n = name ?? (await host.askText?.("새 DB", "DB(폴더) 이름", "새 DB"));
  if (!n || !String(n).trim()) return null;
  const folder = await createFolderDb(host, parent, String(n).trim());
  await openFolderDb(folder);
  return folder;
}
registerFolderDb({ isFolderDb, openFolderDb });

/** 폴더 DB 페이지를 el 에 붙인다(앱의 '::db:' 탭이 부름) */
export function mountFolderDbPage(el, folder) {
  if (!host) { el.textContent = "DB 페이지를 붙일 앱이 아직 준비되지 않았어요."; return { refresh() {}, destroy() {} }; }
  const handle = mountFolderPage(el, folder, host);
  const entry = { handle, el };
  live.add(entry);
  return { ...handle, refresh: () => handle.refresh(), destroy: () => { live.delete(entry); handle.destroy(); } };
}

/** DB 보기 하나를 el 안에 붙인다. opts.onSource(새 YAML) 가 있으면 도구 줄을 단다. 돌려줌: handle({refresh, destroy}) */
export function mountOdbBox(el, source, opts = {}) {
  if (!host) { el.textContent = "DB 보기를 붙일 앱이 아직 준비되지 않았어요."; return { refresh() {}, destroy() {} }; }
  const base = { getNotes: () => host.getNotes(), onEdit: host.onEdit, onOpen: host.onOpen, resolveCover: host.resolveCover };
  let handle;
  if (!opts.onSource) handle = mountOdb(el, source, base);
  else handle = mountInline(el, source, base, opts);
  const entry = { handle, el };
  live.add(entry);
  return { refresh: () => handle.refresh(), destroy: () => { live.delete(entry); handle.destroy(); } };
}

/** 인라인 DB: 도구 줄 + 보기. 도구 줄·열 끌기로 바꾼 설정은 onSource(YAML) 로 펜스에 다시 쓴다. */
function mountInline(el, source, base, opts) {
  const doc = el.ownerDocument;
  let spec;
  try { spec = parseDBSpec(source); } catch { return mountOdb(el, source, base); } // 잘못된 설정은 2차처럼 오류 문구
  const wrap = doc.createElement("div");
  wrap.className = "odb-inline";
  const toolHost = doc.createElement("div");
  const viewHost = doc.createElement("div");
  wrap.append(toolHost, viewHost);
  el.replaceChildren(wrap);
  let view = null, search = "", schema = null, config = null, alive = true;
  const folder = spec.source.folder;
  const write = (next) => { try { opts.onSource(stringifyDBSpec(next)); } catch (e) { host.toast?.(`DB 설정을 쓰지 못했어요: ${errText(e)}`, "err"); } };
  const props = () => {
    const seen = new Set(spec.columns);
    for (const p of config?.properties ?? []) seen.add(p.name);
    let i = 0;
    for (const n of normalizeNotes(host.getNotes())) {
      if (folder && !n.path.startsWith(folder + "/")) continue;
      for (const k of Object.keys(n.frontmatter)) seen.add(k);
      if (++i > 300) break;
    }
    return [...seen].filter((p) => p !== "@path");
  };
  // 보기 인스턴스(노트·펜스 자리)마다 — 같은 source·view 인 다른 블록과 고른 행을 섞지 않게. 자리를 모르면 이번 붙이기만
  const stateKey = opts.stateKey ? `${opts.stateKey}|${spec.view}` : null;
  if (stateKey && !inlineRowState.has(stateKey)) { if (inlineRowState.size > 50) inlineRowState.clear(); inlineRowState.set(stateKey, { selected: new Set(), focus: null }); }
  const rows = rowActions(host, {
    folder, state: stateKey ? inlineRowState.get(stateKey) : undefined,
    writeOrder: async (keys, { clearSort = false } = {}) => {
      try { await opts.onSource(stringifyDBSpec({ ...spec, order: keys, ...(clearSort ? { sort: [] } : {}) })); }
      catch (e) { host.toast?.(`DB 설정을 쓰지 못했어요: ${errText(e)}`, "err"); }
    },
  });
  const pcols = propColumns({ doc, wrap, host, spec: () => spec, write, props: () => props(), redraw: () => draw() });
  function draw() {
    if (!alive) return;
    toolHost.replaceChildren(renderToolbar(doc, {
      spec, props: props(), schema, search, viewTypes: true, applyOnClose: true,
      onSpec: (next) => write(next),
      onSearch: (q) => { search = q; view?.setSearch?.(q); },
      onNew: host.createNote ? async (tplId) => {
        const path = await host.createNote(folder, "제목 없음", pcols.newRowText(`---\ncreated: ${JSON.stringify(new Date().toISOString().slice(0, 16))}\n---\n`));
        const id = tplId ?? config?.template;
        if (id) {
          try {
            const mod = await import("../pages/templates.js");
            const tpl = (await mod.listTemplates()).find((t) => t.id === id);
            if (tpl) await mod.applyTemplate(path, tpl);
          } catch (e) { host.toast?.(`틀을 입히지 못했어요: ${errText(e)}`, "warn"); }
        }
        host.onOpen?.(path);
      } : null,
      templates: async () => { try { const mod = await import("../pages/templates.js"); return (await mod.listTemplates()).map((t) => ({ id: t.id, name: t.name })); } catch { return []; } },
      defaultTemplate: config?.template ?? null,
    }));
    view?.destroy();
    view = renderView(viewHost, spec, host.getNotes(), {
      ...base, schema: schema ?? undefined, search, groupRows: true,
      prepare: schema ? (rows) => computeRows(rows, { schema, resolve: (t, f) => host.resolve?.(t, f) ?? null, lookup: (p) => { const n = host.getNotes().get(p); return n ? normalizeNotes(new Map([[p, n]]))[0] : null; }, fileMeta: (p) => host.fileMeta?.(p) }) : undefined,
      resolveLink: (t, f) => host.resolve?.(t, f) ?? null,
      rowActions: rows, // 행 우클릭 메뉴·끌어 옮기기 — 순서는 펜스 안 order(2026-10-24)
      headerCell: (th, prop) => attachHeader(th, prop, {
        onMenu: (cell) => headMenu(cell, prop),
        onMove: (from, to) => write({ ...spec, columns: moveColumn(spec.columns, from, to) }),
        onWidth: (p, w) => write({ ...spec, widths: { ...spec.widths, [p]: w } }),
      }),
      addColumn: (th) => pcols.addColumn(th), cellEditor: (note, prop) => pcols.cellEditor(note, prop),
    });
  }
  function headMenu(th, prop) {
    const old = wrap.querySelector?.(".odb-prop-menu");
    old?.remove();
    const pop = doc.createElement("div");
    pop.className = "odb-pop odb-float odb-prop-menu";
    const item = (label, fn) => { const b = doc.createElement("button"); b.type = "button"; b.className = "odb-pop-item"; b.textContent = label; b.addEventListener("click", () => { pop.remove(); fn(); }); return b; };
    pop.append(
      item("↑ 오름차순 정렬", () => write({ ...spec, sort: [{ prop, dir: "asc" }] })),
      item("↓ 내림차순 정렬", () => write({ ...spec, sort: [{ prop, dir: "desc" }] })),
      item("← 왼쪽으로", () => { const i = spec.columns.indexOf(prop); if (i > 0) write({ ...spec, columns: moveColumn(spec.columns, prop, spec.columns[i - 1]) }); }),
      item("→ 오른쪽으로", () => { const i = spec.columns.indexOf(prop); if (i >= 0 && i < spec.columns.length - 1) write({ ...spec, columns: moveColumn(spec.columns, prop, spec.columns[i + 1]) }); }),
    );
    if (prop !== "@name") pop.append(item("이 보기에서 숨기기", () => write({ ...spec, columns: spec.columns.filter((c) => c !== prop) })));
    const hidden = props().filter((p) => !spec.columns.includes(p) && !p.startsWith("@"));
    for (const p of hidden.slice(0, 20)) pop.append(item(`+ '${p}' 열 보이기`, () => write({ ...spec, columns: [...spec.columns, p] })));
    pcols.headMenu(pop, prop, item, th);
    pop.append(item("닫기", () => {}));
    const r = th.getBoundingClientRect?.(), rr = wrap.getBoundingClientRect?.();
    if (r && rr && pop.style) { pop.style.left = `${Math.max(0, r.left - rr.left)}px`; pop.style.top = `${r.bottom - rr.top + 4}px`; }
    pop.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e)) pop.remove(); });
    wrap.append(pop);
    pop.querySelector?.("button")?.focus?.();
  }
  draw();
  // 원본 폴더가 폴더 DB 면 그 속성 종류(색 태그·체크박스·수식…)로 보인다
  if (host.hasFile?.(configPath(folder)) && host.readText) {
    host.readText(configPath(folder)).then((t) => { if (!alive) return; config = parseConfig(t); schema = schemaOf(config); draw(); }, () => {});
  }
  return {
    refresh: () => { if (view) view.refresh(host.getNotes()); },
    destroy: () => { alive = false; view?.destroy(); },
  };
}

/** 템플릿 단추 하나 */
export function mountButtonBox(el, source, fromPath) {
  const doc = el.ownerDocument;
  let spec;
  try { spec = parseButtonSpec(source); }
  catch (e) {
    const p = doc.createElement("p");
    p.className = "odb-error";
    p.setAttribute("role", "alert");
    p.textContent = `단추 설정을 확인해 주세요: ${errText(e)}`;
    el.replaceChildren(p);
    return null;
  }
  const b = doc.createElement("button");
  b.type = "button";
  b.className = "note-button";
  b.textContent = spec.label;
  b.title = `'${spec.template}' 템플릿으로 새 노트${spec.target ? ` (${spec.target} 폴더)` : ""}`;
  b.addEventListener("click", async () => {
    if (!host || !host.runButton || b.disabled) return;
    b.disabled = true;
    try { await host.runButton(spec, fromPath); } finally { b.disabled = false; }
  });
  el.replaceChildren(b);
  return spec;
}

/** 노트 글에서 k 번째 ```odb 펜스(원문이 oldSource 와 같은 것)의 몸통을 newSource 로 바꾼 글. 그 자리 원문이 다르면 null — 같은 YAML 의 다른 펜스로 옮겨 찾지 않는다. */
export function replaceOdbSource(text, k, oldSource, newSource) {
  const blocks = extractOdbBlocks(text);
  const target = blocks[k] && blocks[k].yaml === oldSource ? blocks[k] : null;
  if (!target) return null;
  const lines = text.split("\n");
  // line = 여는 줄(1부터), endLine = 닫는 줄(1부터) → 몸통은 그 사이 줄
  const body = newSource.replace(/\r?\n$/u, "").split("\n");
  const cr = lines[target.line - 1].endsWith("\r") ? "\r" : "";
  lines.splice(target.line, target.endLine - target.line - 1, ...body.map((l) => l + cr));
  return lines.join("\n");
}

/** 읽기 화면(또는 끼워 보기) root 안에서 이 렌더 결과(result)가 만든 자리만 찾아 붙인다 */
export function mountWidgets(root, result, fromPath) {
  if (!result || !result.nonce) return 0;
  let n = 0;
  for (const slot of root.querySelectorAll(`.widget-slot[data-slot^="${result.nonce}:"]`)) {
    const k = Number(slot.dataset.slot.slice(result.nonce.length + 1));
    if (slot.dataset.widget === "odb" && result.odb[k]) {
      const old = result.odb[k].source;
      // 3차 C: 읽기 화면의 인라인 DB 도구 줄 → 노트 파일의 그 펜스를 고쳐 저장
      const onSource = fromPath && host?.readText && host?.writeNote ? async (next) => {
        const text = await host.readText(fromPath);
        const out = replaceOdbSource(text, k, old, next);
        if (out === null) { host.toast?.("이 DB 보기의 원문을 찾지 못했어요. 원문에서 고쳐 주세요.", "warn"); return; }
        await host.writeNote(fromPath, out);
        host.rerender?.(fromPath);
      } : undefined;
      mountOdbBox(slot, old, { onSource, stateKey: fromPath ? `${fromPath}|${k}` : undefined }); n++;
    }
    else if (slot.dataset.widget === "button" && result.buttons[k]) { mountButtonBox(slot, result.buttons[k].source, fromPath); n++; }
  }
  return n + mountCalc(root, result, fromPath);
}

/** 다른 노트가 바뀌면 열린 DB 보기를 모두 새로 그린다(화면에서 떨어진 것은 정리) */
export function refreshDbViews() {
  for (const e of [...live]) {
    if (!e.el.isConnected) { live.delete(e); try { e.handle.destroy(); } catch { /* 이미 닫힘 */ } continue; }
    e.handle.refresh();
  }
}
export function liveDbViews() { return live.size; }
// 화면 시험(screen.mjs '3차 C')이 폴더 DB 를 열고 다시 그리게 하는 고리
if (typeof window !== 'undefined') window.__odysseyDb = { openFolderDb, newFolderDb, refreshDbViews, liveDbViews };

/** 새 베이스: 지금 폴더를 행으로 삼는 표 보기 뼈대(SPEC 5절 저장 형식) */
export function baseSkeleton(folder = "") {
  const f = String(folder || "");
  return "```odb\n" + `source: '${f.replace(/'/g, "''")}'\n` + "view: table\ncolumns: ['@name']\n```\n";
}
