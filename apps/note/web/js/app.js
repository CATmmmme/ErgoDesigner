// ErgoNote 앱 — 볼트 열기, 탐색기, 탭, 원문·읽기, 링크·백링크, 태그, 찾기, 빠른 이동, 명령, 그래프, 캔버스, 동기화.
import { isImeKeyEvent } from "./ime.js";
import { markPreview } from "./previewmark.js";
import { h, icon, toast, dialog, askText, confirmDanger, confirmPlain, contextMenu, closeMenu, isMenuOpen, fmtTime, fmtBytes, debounce, isDialogOpen, closeTopDialog, copyText, leave } from "./ui.js";
import { singleFlight } from "./singleflight.js";
import { recoveryUI } from "./ui/recovery.js";
import { fileMenuItems } from "./ctxmenu.js"; // 우클릭 메뉴 항목(사용자 2026-10-25 노션처럼)
import { createEditor } from "./editor.js";
import { renderMarkdown, slugify } from "./markdown.js";
import { noteName, basename, dirname, extname, rewriteLinks, wordCount, parseFrontmatter } from "./links.js";
import { VaultIndex, isNote, isCanvas, fuzzyScore, parseQuery } from "./vaultindex.js";
import { uniquePath, importFiles, inCreateQueue, normPath, enc, dec } from "./vaultfs.js";
import { kvGet, kvSet, kvDel, kvAll, IdbVault, addSnapshot, listSnapshots, pruneSnapshots } from "./storage.js";
import { keepScroll } from "./scrollkeep.js"; // 탭마다 스크롤 자리 기억(R0714)
import { tauriAvailable, tauriMobile, pickTauriFolder, appPrivateVault, TauriVault, canResumeVault, vaultMetaFor } from "./vault-tauri.js"; // 설치형(Tauri) PC 폴더 볼트
import { htmlScripts } from "./htmlscripts.js";
import { fileKind, fileIcon, mimeOf, decodeText, pdfRef, memoPath, imageNeighbors, editedName, TEXT_MAX, BLOB_MAX, STREAM_MIN, otherView, mediaView, pdfView, imageView, sheetView, htmlView, parseCsv, csvDelim } from "./fileview.js"; // 노트 아닌 파일 보기·고치기(사용자 2026-10-25)
import { SyncApi, SyncClient, SyncError, MassDeleteError, syncIgnored, syncProgressText, fileSyncMark, conflictName, copyNamed, isBig, autoSyncEnabled, syncVersionText, restoreVersionBytes } from "./sync.js";
import { mergeText } from "./merge3.js";
import { coreLoadError } from "./core.js"; // WASM 핵심을 못 올렸으면 시작 때 알림(R0625 결함 찾기 B)
import { openSession } from "./docdisk.js"; // 열린 문서의 디스크 일(저장·다시 읽기) — 볼트 세션
import { createVaultHeader, openVaultHeader, WrongPasswordError } from "./vaultcrypto.js";
import { GraphView, graphForm } from "./graphview.js";
import { normalizeSettings as normalizeGraph } from "./graphlayout.js";
import { CanvasView } from "./canvasview.js";
import { setDbHost, forgetDbRows, mountWidgets, refreshDbViews, baseSkeleton, mountFolderDbPage, openFolderDb, newFolderDb } from "./db/mount.js";
import "./db/editorwidget.js";
import { createVaultEditor } from "./db/frontmatter.js";
import { blockText, findBlockLine, ensureBlockId, blockLink } from "./blockref.js";
import { fillTemplate, buttonNoteName } from "./notebutton.js";
import { pushRecent, remapPaths, toggleFavorite } from "./favorites.js";
import { serializeSafe, exportDocument, exportFileName, EXPORT_CSS, EXPORT_PAPERS, readExportPaper, saveExportPaper } from "./exportnote.js";
// 3차 A(노션식 페이지): 페이지 나무·홈·찾기·틀·페이지 스타일 — web/js/pages/
import { setPagesHost } from "./pages/host.js";
import { senseNotes, mergeNoteHits } from "./sense.js"; // 뜻 찾기 줄(R0747)
import { isUntitledName, titleToFileName, subFolderOf, crumbParts, pageClassName, pageStyle, styleValue, PAGE_FONTS, todayName, buildPageTree } from "./pages/core.js";
import { renderPageTree, renderHome, openFinder, templatePicker, updateTemplatePicker, subpageList, showAllRows, showNearRows, TREE_VIEWS } from "./pages/views.js";
import { DEFAULT_TEMPLATE_FOLDER } from "./pages/templates.js";
import { noteSettings, applyNote } from "./ui/shellsettings.js"; // ErgoDesigner 설정 탭 한 틀에 알리는 줄(R0746 나2 2단계)
import { emptySel, clickSelect, keySelect, toggleFocus, selectAll, pruneSel, typeAhead, marqueeSelect, dropPos, dropFolder, planMove, topLevel, pushUndo, undoPairs } from "./pages/select.js"; // 페이지 나무 여러 개 고르기(사용자 2026-10-24)
import { ORDER_PATH, MANUAL, emptyOrder, normalizeOrder, cloneOrder, treeDirs, seedOrder, setFolder, placeNames, nudgeNames, remapOrder, dropFromOrder, orderText } from "./pages/order.js"; // 페이지 목록 직접 순서(사용자 2026-10-24)
import { setBlockHost } from "./blocks/host.js"; // 3차 B: 블록 위젯 고리
import { setPanesHost, attachPanes, buildPanes, renderPaneTabs, paneShow, paneShowAll, paneAfterClose, paneCycle, paneDocSync, paneMarkDirty, inFocusedPane, sameP, openBeside, togglePin } from "./panes/panes.js"; // 화면 분할·탭 그룹
import { othersToClose, canCloseTab, PINNED_CLOSE_MSG } from "./panes/tree.js"; // 고정 탭 빼고 닫을 탭
import { parseMarks } from "./blocks/notion.js"; // 찾기 결과 발췌에서 줄 끝 속성 숨김(사용자 2026-10-25)
import { isHiddenPage, setHiddenPages, liveHidden, remapHidden, dropHidden, followExternal, graphWithoutHidden } from "./pages/hide.js"; // 목록에서 숨기기(사용자 2026-10-25)
import { enhancePreview } from "./blocks/preview3.js";
import { BLOCKS_EXPORT_CSS, BLOCKS_EXPORT_VARS } from "./blocks/exportcss.js";
import { saveImage, saveAttachment } from "./pasteimage.js"; // 그림 붙여넣기·끌어 놓기(사용자 2026-10-24)
import { mountNoteProps, propsCommand } from "./props/panel.js"; import { setPropsHost, forgetTypes } from "./props/host.js"; import { TYPES_PATH } from "./props/proptypes.js"; // 노트 속성 칸(사용자 2026-10-24)
import { cardSettings, cardNow, setCard, loadCard } from "./ui/cardbg.js"; // 카드 바탕(R0645 — 번짐·테마 고르기는 뺌) — 불러오면 바로 적용
import { initMobile, thisDevice } from "./ui/mobile.js"; // 안드로이드(폰) 판 표식·시스템 막대 색(R0688)
import { colorSettings, themeSettings, colorAvailable, setTheme, withAppDefaults, holdAppDefaults, onColorsApplied, accentState, setAccent } from "./ui/appcolor.js"; // 앱 대표색(R0660) — 불러오면 바로 적용, 설치형에서만 동작. 테마(어둡게·밝게, R0662)를 붙이는 한 곳도 여기
import { settingsLayout, controlState, CAT_KEY } from "./ui/settingsview.js"; // 설정 창 갈래 배치(사용자 2026-10-25 옵시디언·노션처럼)
import "./ui/titlebar.js"; // 설치형 창 제목 줄(사용자 2026-10-25) — Tauri 일 때만 창 단추·끌기, 웹 판은 아무것도 안 함
import { noteInvoke, hostInvoke, embedded } from "./host.js"; // 노트 플러그인 명령·단독판 실행 파일 명령 어댑터(R0714)
import { designerSyncOn, fetchLink, keysFromLink, designerConf, sameLink, moveToDesigner, moveBackFromDesigner, designerStateKey, designerBaseKey, connectionIdentity, dropStaleDesignerState, reasonText } from "./designer_sync.js"; // 디자이너 안 노트 동기화(R0739 4c)
import { installErgoLinkQueue, installErgoLinkClicks, openErgoUri, ergoTextAnchor, openPadFile, linkOf, mdLink, noteLabel, headingOf, ergoOutcome, findNote } from "./ui/ergolink.js"; // ErgoDesigner 안 `ergo://` 링크(R0726)
import { reportVault, shellVault, installErgoVault } from "./ui/ergovault.js"; // ErgoDesigner 한 볼트(R0739)
import { installErgoSearch } from "./ui/ergosearch.js"; // ErgoDesigner 한 곳에서 찾기의 노트 몫(R0726 3단계)
import { showErgoCard, closeErgoCard, replaceLinkLabel, findLinkLabels } from "./ui/ergocard.js"; // 패드·허브 링크 카드(R0726 2단계)
import { startOpenFiles } from "./ui/openfiles.js"; // 런처가 넘긴 .md 파일 열기(R0672)
import { initTray, initShellQuit } from "./ui/tray.js"; // 설치형 트레이(사용자 2026-10-25) — 닫기는 트레이로 숨기기, 끝내기는 트레이 메뉴
import { insertCard } from "./blocks/slashmenu.js"; // 노트 안 카드(사용자 2026-10-24)
import { HOME_PATH, DEFAULT_HOME, coverColorOf, COVER_COLORS } from "./pages/homespec.js"; // 꾸미는 홈·표지 색(사용자 2026-10-25)
import { renderHomeBlock, mountHomeSlots, openCoverPalette } from "./pages/homeblocks.js";
/** 노트 편집기에 줄 그림 저장 고리 */
import { openInk, inkAvailable, inkOpen, closeInk } from "./ui/inkpad.js"; // S펜 필기 칸(사용자 2026-12-01) — 안드로이드(폰 표식)에서만 연다
import { diagramOverlayOpen, closeDiagramOverlay } from "./blocks/diagram-edit.js"; // 도식 고치기 창·종류 판 — 열린 채 노트를 바꾸지 않는다(R0748)
import { popoverOpen, closePopover } from "./blocks/emoji.js";
import { closeOdbPop } from "./db/popclose.js";
import { svgToInk, inkToSvg, sniffInk, inkName } from "./ink.js";
const imageSaver = (notePath) => async (file) => (await saveImage(file, { vault: S.vault, notePath, rule: S.settings.attachmentFolder, refresh: refreshFiles, linkText: (p) => S.index.resolver.linkText(p) })).link;
/** 읽기·편집 표시 칩 맞추기 */
const syncEditChip = (on) => { const c = document.querySelector(".navbar .edit-chip"); if (c) { c.dataset.state = on ? "edit" : "read"; c.lastChild.textContent = on ? "편집" : "읽기"; c.title = on ? "읽기로 바꾸기 (Esc)" : "편집으로 바꾸기 (본문 더블클릭)"; } };
const toggleEditing = () => { const ed = S.view && S.view.editor; if (ed && ed.toggleEditing) ed.toggleEditing(); };

const root = document.documentElement;
const appEl = document.getElementById("app");
const TEXT_EXT = new Set(["md", "canvas", "txt", "json", "css", "csv"]);
const IMG_EXT = new Set(["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"]);
const HIDDEN_TOP = new Set([".odyssey", ".trash", ".git", ".obsidian", ".ergo"]);
const GRAPH_TAB = "::graph";
const DB_TAB = "::db:"; // 3차 C: '::db:<폴더>' = 폴더 DB 전체 페이지
const NEW_TAB = "::new";
const HOME_TAB = "::home"; // 3차 A 홈
/** 탭 경로가 파일이 아닌 특별한 보기(그래프·새 탭)인지 */
const isSpecial = (p) => !p || p.startsWith("::");
const PAGE_EMOJI = ["📄", "📘", "📝", "💡", "📌", "⭐", "🔥", "✅", "📅", "🧭", "🗂️", "🧪", "🛠️", "🎯", "📊", "🧠", "💬", "🌱", "🚀", "🎨", "🔒", "📷", "🎵", "❤️"];

// ---------- 테마(어둡게가 기본, 밝게는 data-theme="light") ----------
// 원문 수정(사용자 2026-10-25 '원문 수정' 켜기, 기본 끔, 이 기기만 — localStorage)
const rawEditOn = () => localStorage.getItem("odyssey.rawEdit") === "1";
function setRawEditPref(on) {
  localStorage.setItem("odyssey.rawEdit", on ? "1" : "0");
  if (S.view && S.view.editor && S.view.editor.setRawEdit) S.view.editor.setRawEdit(on);
  window.__ergoSettingsChanged?.(); // 앱 안 어디서 바꿔도(팔레트·설정 창·설정 탭) 설정 탭이 따라온다(나2 결함 찾기 1회차 3)
}
// 시작은 어둡게(R0620 에서 밝은 테마를 뺐고 R0662 에서 밝게를 다시 더함) — 옛 `odyssey.theme`(light·system)은 읽지 않고 걷는다. 밝게로 바꾸는 것은 둘째 마디(색 파일의 테마 줄)가 setTheme 로 한다.
if (!root.dataset.theme) setTheme("dark"); // 설치형은 Rust 가 창을 만들 때 밝게를 미리 붙여 둘 수 있다(R0662 W4) — 그것을 어둡게로 되돌리지 않는다. 뒤이어 오는 app_colors 답이 어느 쪽이든 덮는다
try { localStorage.removeItem("odyssey.theme"); } catch { /* 저장소 못 써도 어둡게 */ }
delete root.dataset.layout;
initMobile(root); // 폰 판이면 data-mobile 을 달고 테마를 앱에 알린다(css/mobile.css — 표식 밑에서만 걸림). 데스크톱은 아무 일도 안 한다
const phoneUi = () => root.dataset.mobile === "1";
const narrowMq = matchMedia("(max-width: 760px)"); // theme.css --narrow 와 같은 값
const isNarrow = () => narrowMq.matches;

const HTML_SCRIPTS = htmlScripts({ defaultOff: window.__ergo?.htmlScriptsOff === true }); // .html 그려 보기에서 스크립트를 끈 경로(세션 메모리, htmlscripts.js)
const S = {
  vault: null, meta: null, index: new VaultIndex(), v: null, // v: 볼트 세션(newSession) — 열린 문서의 디스크 일
  settings: { defaultMode: "source", newNoteFolder: "", showHidden: false, bookmarks: [] },
  ws: { tabs: [], active: -1, side: "files", right: "backlinks", open: {}, graph: {}, localGraph: {}, sort: "name", wide: {}, backCollapsed: false, backSort: "name", unlinkedOpen: false, tagSort: "count" },
  docs: new Map(), // 경로 → {text, saved, dirty}
  view: null, // 지금 보이는 보기 {kind, path, editor?, canvas?, graph?}
  sync: null, keys: null, header: null, syncing: null, // syncing: 이 볼트의 동기화 {vault, live, done} (syncNow)
  searchQuery: "",
  order: emptyOrder(), orderMtime: 0, // 페이지 목록 직접 순서(pages/order.js)
};

// ---------- 시작 ----------
async function boot() {
  const coreErr = coreLoadError();
  if (coreErr) toast(coreErr.message, "err", 30000);
  pruneSnapshots().catch(() => {});
  const last = localStorage.getItem("odyssey.lastVault");
  if (last) {
    const meta = await kvGet("vaults", last).catch(() => null);
    // 마지막 볼트로 조용히 돌아온다(R0714 상태 기억). 폴더 볼트는 폴더가 지금 읽힐 때만 — 없어졌거나 범위가 풀렸으면 폴더 고르기 창을 띄우지 않고 시작 화면으로
    if (await canResumeVault(meta)) { await openVault(meta).catch(() => startScreen()); return; }
  }
  // ErgoDesigner 탭: 열 만한 마지막 볼트가 없고 껍데기에 '한 볼트'가 정해져 있으면 그 폴더를 연다(R0739)
  const cur = await shellVault(window);
  if (cur) {
    const meta = vaultMetaFor(cur.path, cur.name, (await kvAll("vaults").catch(() => [])).map(([, v]) => v));
    if (await canResumeVault(meta)) { await openVault(meta).catch(() => startScreen()); return; }
  }
  startScreen();
}

async function startScreen() {
  closeVaultView();
  setErgoCmdState("start");
  const vaults = (await kvAll("vaults").catch(() => [])).map(([, v]) => v).sort((a, b) => (b.opened || 0) - (a.opened || 0));
  const list = h("div", { class: "list" });
  if (!vaults.length) list.append(h("div", { class: "empty", text: "아직 연 볼트가 없어요." }));
  for (const v of vaults) {
    list.append(h("div", { class: "vault-line" },
      h("button", { type: "button", class: "vault-row grow", on: { click: () => openVault(v).catch((e) => toast(e.message, "err")) } },
        icon(v.kind !== "idb" ? "folder" : "lock"), h("span", { class: "grow" }, h("span", { class: "vault-name", text: v.name }), h("span", { class: "small muted", text: v.kind !== "idb" ? (phoneUi() ? "이 기기 폴더" : "이 PC 폴더") : "브라우저 안 볼트" })), h("span", { class: "chev" }, icon("chev"))),
      h("button", { type: "button", class: "ib", title: "목록에서 빼기", "aria-label": "목록에서 빼기", on: { click: async () => {
        if (await confirmDanger("목록에서 빼기", v.kind !== "idb" ? "목록에서만 빼요. 폴더의 파일은 그대로 있어요." : "브라우저 안 볼트를 목록에서 빼요. 안의 노트는 브라우저에 남아 있지만 다시 열 수 없어요. 동기화 서버에 올렸다면 서버에서 다시 받을 수 있어요.", "빼기")) {
          await kvDel("vaults", v.id); startScreen();
        } } } }, icon("x"))));
  }
  appEl.replaceChildren(h("div", { class: "start" }, h("div", { class: "start-inner" },
    h("div", { class: "start-head" }, h("h1", { class: "grow", text: embedded(window) ? "노트" : "ErgoNote" })),
    h("p", { class: "lead", text: phoneUi() ? "마크다운 노트를 이 기기에 두고, 링크로 잇고, 내 서버로만 동기화해요. 계정도 구독도 없어요." : "마크다운 노트를 내 PC 에 두고, 링크로 잇고, 내 서버로만 동기화해요. 계정도 구독도 없어요." }),
    h("section", { class: "start-sec" }, h("h2", { text: "최근 볼트" }), list),
    h("section", { class: "start-sec" }, h("h2", { text: "새로 열기" }),
      // 안드로이드(R0688): PC 폴더 고르기는 plugin-dialog 가 아직 못 한다 — 앱 전용 폴더 안 볼트 하나만
      tauriMobile()
        ? h("button", { type: "button", class: "btn primary", on: { click: pickAppFolder } }, icon("folder-open"), "이 기기 앱 폴더에 볼트 열기")
        : h("button", { type: "button", class: "btn primary", disabled: tauriAvailable() ? null : "", on: { click: pickFolder } }, icon("folder-open"), "PC 폴더를 볼트로 열기"),
      h("button", { type: "button", class: "btn", on: { click: newBrowserVault } }, icon("plus"), "브라우저 안에 새 볼트 만들기"),
      embedded(window) ? null : h("button", { type: "button", class: "btn", on: { click: receiveFromServer } }, icon("sync"), "동기화 서버에서 받기")), // 디자이너 안에서는 동기화 연결을 디자이너 설정에서 한다(N4)
    phoneUi() ? null : h("p", { class: "small muted", text: "단축키: Ctrl+O 빠른 이동 · Ctrl+P 찾기 · Ctrl+Shift+P 명령 · Ctrl+N 새 노트 · Ctrl+E 원문 보기 · Ctrl+Shift+F 볼트에서 찾기" }))));
}

async function pickFolder() {
  try {
    // 볼트 목록 저장소(IndexedDB)가 깨져도 폴더는 연다 — 목록만 비어 보임
    const meta = await pickTauriFolder((await kvAll("vaults").catch(() => [])).map(([, v]) => v));
    if (meta) await openVault(meta);
  } catch (e) {
    toast("폴더를 열지 못했어요: " + e.message, "err");
  }
}

async function pickAppFolder() {
  try {
    const meta = await appPrivateVault((await kvAll("vaults").catch(() => [])).map(([, v]) => v));
    await openVault(meta);
  } catch (e) {
    toast("앱 폴더를 열지 못했어요: " + (e.message || e), "err");
  }
}

async function newBrowserVault(_e, name) {
  const n = name || await askText("새 볼트", "볼트 이름", "내 노트", { okLabel: "만들기" });
  if (!n || !n.trim()) return null;
  const meta = { id: "v" + Date.now().toString(36), name: n.trim(), kind: "idb" };
  await openVault(meta, true);
  return meta;
}

async function receiveFromServer() {
  const meta = await newBrowserVault(null, await askText("서버에서 받기", "이 기기에서 쓸 볼트 이름", "동기화 볼트", { okLabel: "다음" }));
  if (!meta) return;
  showSide("sync");
  toast("동기화 판에서 서버 주소와 기기 등록 코드를 넣어 주세요.", "info");
}

let recovery = null;
async function openVault(meta, fresh = false) {
  // 모르는 종류(걷어낸 브라우저 폴더 볼트 "fsa" 포함)를 빈 브라우저 저장소로 열면 동기화가 원격 노트를 지운다 — 열지 않는다. 저장된 동기화 설정·키는 그대로 둔다
  if (meta.kind !== "tauri" && meta.kind !== "idb") throw new Error(meta.kind === "fsa" ? "브라우저 폴더 볼트는 더 이상 열 수 없어요. 같은 폴더를 'PC 폴더를 볼트로 열기'로 다시 골라 주세요." : "이 볼트는 열 수 없어요(알 수 없는 종류).");
  if (S.vault && !(await flushBeforeLeave())) return false;
  S.vault?.close?.(); // 브라우저 저장소: 앞 볼트의 쓰기 잠금을 먼저 놓는다 — 시작 화면에서 같은 볼트를 다시 열어도 이 탭이 잡게
  let vault;
  if (meta.kind === "tauri") {
    vault = await new TauriVault(meta).open();
  } else {
    vault = await new IdbVault(meta.id, meta.name).open();
  }
  meta.opened = Date.now();
  // 브라우저 저장소 볼트는 위 open() 이 이미 IndexedDB 를 씀 — 여기 실패는 '최근 볼트' 기록만 못 남긴 것
  await kvSet("vaults", meta.id, meta).catch((e) => toast("최근 볼트 목록을 저장하지 못했어요(노트는 그대로 쓸 수 있어요): " + (e && e.message || e), "err"));
  localStorage.setItem("odyssey.lastVault", meta.id);
  reportVault(window, meta, toast); // ErgoDesigner 탭: 열린 PC 폴더 볼트를 껍데기에 알린다(첫 볼트면 '한 볼트'가 된다, R0739)
  if (S.vault && S.vault.unwatch) S.vault.unwatch(); // 설치형: 앞 볼트의 바뀜 알림 끄기
  if (vault.readOnly) {
    toast("다른 탭에서 열려 있어 읽기 전용입니다. 이 탭에서 고친 내용은 저장되지 않아요.", "warn");
    vault.freed.then(() => { if (S.vault === vault) toast("다른 탭이 닫혔어요. 새로고침하면 이 탭에서 쓸 수 있어요.", "info"); });
  }
  recovery?.dispose(); recovery = null;
  ergoCmdState = "loading"; S.vault = vault; S.meta = meta; S.docs.clear(); S.index = new VaultIndex(); forgetTypes(); forgetCovers(); forgetEmbeds(); // 앞 볼트의 types.json 캐시로 덮어쓰지 않게(R0446)
  S.v?.close(); S.v = newSession(vault, meta); // 열린 문서의 디스크 일은 볼트마다 새 세션 — 옛 세션은 닫아 늦은 일이 새 볼트에 닿지 않게(S.docs·S.index 가 새것인 뒤)
  HTML_SCRIPTS.clear(); // 앞 볼트에서 끈 .html 스크립트 기억은 새 볼트 같은 경로에 쓰지 않게
  S.sync = null; S.keys = null; S.header = null; S.syncing = null; // 옛 볼트 동기화가 새 볼트의 저장을 붙잡지 않게(그 동기화는 끝나며 자기 것만 푼다)
  liveIndex.cancel(); forgetDbRows(); // 옛 볼트 본문 색인 예약·인라인 DB 고른 행을 새 볼트 같은 경로에 쓰지 않게
  TS.st = emptySel(); TS.clip = null; TS.undo = []; // 나무 고르기·잘라내기·되돌리기 기록은 앞 볼트 경로 — 새 볼트의 같은 이름 파일을 건드리지 않게
  if (fresh) await vault.writeText("환영해요.md", phoneUi() ? WELCOME.replace(/\n> \[!tip\] 단축키\n.*\n/, "") : WELCOME);
  await loadVault();
  await loadSettings();
  await loadOrder(); // 페이지 목록 직접 순서(.odyssey/order.json, 동기화됨)
  if (!vault.readOnly) await resumeMove(); // 지난번 끊긴 이름 바꾸기·옮기기 마저(.odyssey/local/move-job.json)
  S.wsLost = false; const ws = await readJson(".odyssey/workspace.json", true, () => { S.wsLost = true; }); // 못 읽은 배치는 기본값으로 덮어쓰지 않게
  const lastTab = Array.isArray(ws.tabs) ? ws.tabs[ws.active] : null; // 지난번 보던 탭(없어진 노트면 아래 거름에서 빠져 홈으로 떨어진다)
  S.ws = { tabs: [], active: -1, side: "files", right: "backlinks", open: {}, graph: {}, localGraph: {}, sort: "name", wide: {}, backCollapsed: false, backSort: "name", unlinkedOpen: false, tagSort: "count",
    ...ws, tabs: (ws.tabs || []).filter((t) => isSpecial(t.path) || S.index.files.has(t.path)) };
  // 옛 배치 값 옮기기: 왼쪽 '태그' → 오른쪽 태그 칸, 오른쪽 '링크' → 백링크
  if (S.ws.side === "tags") { S.ws.side = "files"; S.ws.right = "tags"; }
  if (S.ws.right === "links") S.ws.right = "backlinks";
  if (S.ws.right === "agent") S.ws.right = "backlinks"; // 옛 도우미 칸("agent")은 기본 칸으로(R0657)
  delete S.ws.oneRegion; delete S.ws.oneTab;
  if (!S.ws.wide || typeof S.ws.wide !== "object") S.ws.wide = {};
  if (S.ws.active >= S.ws.tabs.length) S.ws.active = S.ws.tabs.length - 1;
  // 3차 A: 한 화면(옛 읽기 탭은 실시간 미리보기로). 옛 넓게 보기(ws.wide)는 머리말 full 이 없을 때 읽기만 한다(노트 파일은 안 고침)
  for (const t of S.ws.tabs) if (t.mode === "preview") t.mode = "source";
  if (!fresh) {
    // 다시 열면 지난번 보던 탭(R0714 상태 기억 — 전에는 늘 홈). 그 탭이 없어졌거나 처음이면 홈으로. 홈 탭은 앞에 늘 하나 둔다
    let hi = S.ws.tabs.findIndex((t) => t.path === HOME_TAB);
    if (hi < 0) { S.ws.tabs.unshift({ path: HOME_TAB }); hi = 0; }
    const back = S.ws.tabs.findIndex((t) => t.path === lastTab?.path && t.pane === lastTab?.pane);
    S.ws.active = back >= 0 ? back : hi;
    // 지난 탭 다시 열기로 열리는 .html 은 스크립트를 끈 채로(끝나지 않는 스크립트가 시작 때마다 앱을 멈추는 되풀이를 끊는다 — 막대에서 켠다)
    HTML_SCRIPTS.restore(S.ws.tabs.filter((t) => !isSpecial(t.path) && fileKind(t.path) === "html").map((t) => t.path));
  }
  attachPanes(S.ws); // 화면 분할·탭 그룹 배치 읽기(workspace.json layout·groups)
  if (!vault.readOnly) await restoreSync(); // 동기화는 쓰는 탭 하나만
  renderShell();
  if (!S.ws.tabs.length) {
    const first = [...S.index.files.keys()].find(isNote);
    if (first) openFile(first);
    else { S.ws.tabs = [{ path: NEW_TAB }]; S.ws.active = 0; showTab(0, true); }
  } else showTab(S.ws.active);
  setErgoCmdState("ready"); // 설정·배치를 다 읽고 화면을 그린 뒤에야 공용 팔레트에 명령(설정 포함)을 알린다 — 그 전에 설정 문이 열리면 창이 기본값으로 뜨고 저장이 볼트 값을 덮는다(R0746 결함 찾기 2회차 1)
  if (vault.watch) vault.watch((paths) => { if (S.vault === vault) refreshWatched(paths).catch(() => {}); }).catch(() => {}); // 설치형: 바깥에서 바뀐 파일 다시 읽기
  if (vault.recoveryCandidates) {
    recovery = recoveryUI({ vault, active: () => S.vault === vault,
      beforeRestore: async (p) => {
        if (S.syncing) throw new Error("동기화가 끝난 뒤 다시 비교해 주세요.");
        if (S.docs.get(p)?.dirty) throw new Error("이 파일에 저장하지 않은 편집이 있어요. 먼저 저장하고 다시 비교해 주세요.");
      },
      afterRestore: async (p) => {
        if (S.vault !== vault) return;
        await refreshFiles();
        if (S.vault !== vault) return;
        await reloadDoc(p); refreshEmbedsOf(p);
        if (S.view?.path === p && !S.view.editor && !S.view.canvas) showTab(S.ws.active, true);
        scheduleAutoSync();
      },
    });
    void recovery.start();
  }
}

const WELCOME = `# 환영해요

ErgoNote 는 마크다운 노트를 링크로 잇는 노트 앱이에요.

- [[둘째 노트]] 처럼 대괄호 두 겹으로 다른 노트를 이어요. 없는 노트를 누르면 새로 만들어져요.
- #태그 를 붙이면 태그 판에서 모아 볼 수 있어요.
- [ ] 할 일 상자는 눌러서 끝낼 수 있어요.

> [!tip] 단축키
> Ctrl+P 찾기 · Ctrl+O 빠른 이동 · Ctrl+Shift+P 명령 · Ctrl+E 원문 보기
`;

// lost: 파일은 있는데 읽기·해석에 실패했을 때 부른다(없는 파일만 정상적인 빈 값)
async function readJson(path, notify = false, lost = () => {}) {
  try {
    const value = JSON.parse(await S.vault.readText(path));
    if (!value || typeof value !== "object" || Array.isArray(value) || (notify && value.tabs !== undefined && !Array.isArray(value.tabs))) throw new Error("저장 형식이 이상해요");
    return value;
  }
  catch (e) {
    if (await S.vault.exists(path).catch(() => true)) { lost(); if (notify) toast("화면 배치를 읽지 못해 기본 배치로 열었어요(원래 파일은 덮어쓰지 않아요): " + e.message, "err"); }
    return {};
  }
}
let workspaceTimer, workspacePending = null, workspaceWriting = null;
function saveWorkspace() {
  if (!S.vault || S.wsLost) return;
  workspacePending = { vault: S.vault, text: JSON.stringify(S.ws, null, 2) };
  clearTimeout(workspaceTimer);
  workspaceTimer = setTimeout(() => flushWorkspace(), 800);
}
async function flushWorkspace() {
  clearTimeout(workspaceTimer);
  if (workspaceWriting) return workspaceWriting;
  if (!workspacePending) return true;
  const run = (async () => {
    while (workspacePending) {
      const next = workspacePending; workspacePending = null;
      try { await next.vault.writeText(".odyssey/workspace.json", next.text); }
      catch (e) {
        if (!workspacePending) workspacePending = next;
        toast("화면 배치를 저장하지 못했어요: " + e.message, "err");
        return false;
      }
    }
    return true;
  })();
  workspaceWriting = run;
  try { return await run; } finally { if (workspaceWriting === run) workspaceWriting = null; }
}
async function loadSettings() {
  S.settingsLost = false; // 있는데 못 읽은 app.json 을 기본값으로 덮어쓰지 않게(파일 없음은 평소대로 새로 만든다)
  S.settings = { defaultMode: "source", newNoteFolder: "", showHidden: false, bookmarks: [], ...(await readJson(".odyssey/app.json", false, () => { S.settingsLost = true; })) };
  if (!Array.isArray(S.settings.bookmarks)) S.settings.bookmarks = [];
  if (!Array.isArray(S.settings.hiddenPages)) S.settings.hiddenPages = []; // 목록에서 숨긴 페이지(app.json, 동기화)
  S.settingsMtime = S.index.files.get(".odyssey/app.json")?.mtime || 0;
  window.__ergoSettingsChanged?.(); // 다른 기기에서 받은 설정이 바뀌었을 수 있다 — 설정 탭이 따라온다(준비 전이면 {ready:false} 로 알릴 뿐)
}
async function saveSettings() {
  try {
    if (S.settingsLost) throw new Error("설정 파일(.odyssey/app.json)을 읽지 못해 덮어쓰지 않았어요. 원문을 확인해 주세요.");
    await S.vault.writeText(".odyssey/app.json", JSON.stringify(S.settings, null, 2)); await refreshFiles();
  }
  catch (e) { toast("설정을 저장하지 못했어요: " + e.message, "err"); throw e; }
}

// 읽기 시작 때의 볼트·색인을 잡아 둔다 — 기다리는 사이 볼트를 바꿨으면 옛 결과를 새 색인에 넣지 않게
const indexGen = () => { const vault = S.vault, index = S.index; return () => S.vault === vault && S.index === index; };
async function loadVault() {
  const same = indexGen();
  const vault = S.vault;
  const list = await vault.list();
  if (!same()) return;
  S.index.setFiles(list);
  if (vault.readTexts) { // 설치형: 본문을 묶어 읽기(Rust vault_read_texts)
    const paths = list.filter((f) => f.kind === "file" && (isNote(f.path) || isCanvas(f.path)) && !f.path.startsWith(".trash/")).map((f) => f.path);
    const texts = await vault.readTexts(paths);
    if (same()) paths.forEach((p, i) => { if (typeof texts[i] === "string") S.index.setNote(p, texts[i]); });
    return;
  }
  for (const f of list) {
    if (f.kind !== "file" || !(isNote(f.path) || isCanvas(f.path)) || f.path.startsWith(".trash/")) continue;
    try { const text = await vault.readText(f.path); if (!same()) return; S.index.setNote(f.path, text); } catch { /* 읽지 못한 파일은 건너뜀 */ }
  }
}

// 감시·동기화·저장이 동시에 불러도 겹쳐 돌지 않게(대형 볼트에서 전체 목록 읽기가 두 번 겹치던 것)
// 감시는 바뀐 경로만 다시 본다(refreshWatched) — 많거나 폴더가 끼거나 순서·종류 기록이면 전체 목록으로
const WATCH_MAX = 200;
const watchedPaths = new Set();
let wantFull = false;
function refreshFiles() { wantFull = true; return refreshRun(); }
function refreshWatched(paths) {
  if (!paths.length || paths.length > WATCH_MAX) wantFull = true;
  else for (const p of paths) watchedPaths.add(p);
  return refreshRun();
}
const refreshRun = singleFlight(async () => {
  const full = wantFull, paths = [...watchedPaths];
  wantFull = false; watchedPaths.clear();
  if (full || !(await refreshSome(paths))) await refreshFilesNow();
});
async function refreshSome(paths) {
  if (paths.some((p) => p === ORDER_PATH || p === TYPES_PATH || p === ".odyssey/app.json")) return false;
  const same = indexGen();
  const stats = await Promise.all(paths.map((p) => S.vault.stat(p)));
  if (!same()) return true; // 볼트가 바뀌었으면 옛 결과는 버림(새 볼트는 openVault 가 다 읽는다)
  const plan = S.index.planWatch(paths, stats);
  if (!plan) return false;
  // 숨긴 페이지 따라가기(followExternal)는 전체 목록으로 본다
  if ((S.settings.hiddenPages || []).length && (plan.gone.length || plan.up.some((f) => !S.index.files.has(f.path)))) return false;
  const before = new Map(plan.up.map((f) => [f.path, S.index.files.get(f.path)?.mtime]));
  S.index.applyFiles(plan.up, plan.gone);
  await readChanged(plan.up, before);
  return true;
}
async function refreshFilesNow() {
  const same = indexGen();
  const list = await S.vault.list();
  if (!same()) return;
  const before = new Map([...S.index.files].map(([p, f]) => [p, f.mtime]));
  const beforeAll = new Set([...S.index.files.keys(), ...(S.index.folders || [])]);
  S.index.setFiles(list);
  // 다른 기기에서 동기화로 받은 설정(즐겨찾기·숨긴 페이지 등)은 다시 읽는다 — 옛 값으로 app.json 을 덮어쓰지 않게
  if ((S.index.files.get(".odyssey/app.json")?.mtime || 0) !== S.settingsMtime) { await loadSettings(); if (!same()) return; }
  // 바깥에서 옮긴 숨긴 페이지 따라가기(설치형 파일 감시·동기화, 사용자 2026-10-25) — 같은 이름이 딱 하나 새로 생겼을 때만
  if ((S.settings.hiddenPages || []).length && beforeAll.size) {
    const fx = followExternal(S.settings.hiddenPages, beforeAll, new Set(list.map((f) => f.path)));
    if (fx.changed && !S.settingsLost) { S.settings.hiddenPages = fx.list; S.vault.writeText(".odyssey/app.json", JSON.stringify(S.settings, null, 2)).catch(() => {}); }
  }
  // 다른 기기에서 동기화로 받은 직접 순서는 다시 읽는다
  if ((S.index.files.get(ORDER_PATH)?.mtime || 0) !== S.orderMtime) await loadOrder();
  if (!same()) return;
  // 동기화·바깥에서 바뀐 속성 종류 기록은 다시 읽게(R0446) — 옛 캐시로 saveType 이 덮어쓰던 것
  const typesMtime = S.index.files.get(TYPES_PATH)?.mtime || 0;
  if (typesMtime !== S.typesMtime) { S.typesMtime = typesMtime; forgetTypes(); }
  await readChanged(list, before);
}
async function readChanged(list, before) {
  const changed = list.filter((f) => f.kind === "file" && (isNote(f.path) || isCanvas(f.path)) && !f.path.startsWith(".trash/") && f.path !== HOME_PATH && (before.get(f.path) !== f.mtime || !S.index.notes.has(f.path))).map((f) => f.path);
  // 바깥 변경을 본 순간 열린 노트의 저장을 멈춘다(notice) — 색인용 본문을 읽는 동안 자동 저장이 바깥 판을 덮지 않게(아래 reloadDoc 이 읽고 풀거나 합치거나 사본으로)
  const saws = new Map(); // 열린 노트 경로 → 읽은 바깥 판을 남기는 saw(text, bytes)
  for (const p of changed) { const saw = S.v?.notice(p); if (saw) saws.set(p, saw); }
  const same = indexGen(), vault = S.vault;
  // 읽은 바깥 본문은 색인에 넣고, 열린 노트면 읽은 때의 저장 기준과 함께 남긴다(saw — reloadDoc 이 진행 중이던 저장에 덮였는지 본다)
  // 비 UTF-8 바이트였던 판은 글로 바뀌며 깨지므로 읽은 바이트도 넘겨 사본을 바이트 그대로 쓴다
  const seeOuter = (p, text, bytes) => {
    S.index.setNote(p, text);
    if (same()) saws.get(p)?.(text, bytes);
  };
  // 바이트를 한 번만 읽고 본문·비 UTF-8 원본 바이트를 거기서 함께 만든다(본문과 바이트를 따로 읽으면 두 읽기 사이 저장이 끼어듦)
  const readSeen = async (p) => { const b = await vault.read(p); const r = decodeText(b); return [r.text, r.bad ? b : undefined]; };
  try {
    if (vault.readTexts && changed.length > 1) { // 설치형: 바뀐 노트 본문 묶어 읽기
      // 열린 노트(saws)는 바이트가 필요하므로 묶음에서 빼고 하나씩 한 번 읽는다(묶음 결과를 버리고 다시 읽으면 그 사이 저장이 원본을 덮는다)
      const open = changed.filter((p) => saws.has(p)), rest = changed.filter((p) => !saws.has(p));
      // 열린 노트를 먼저 읽는다 — 묶음 읽기를 기다리는 사이 진행 중이던 저장이 끝나 바깥 판을 덮지 않게
      for (const p of open) {
        try { const [text, bytes] = await readSeen(p); if (!same()) return; seeOuter(p, text, bytes); } catch { /* 건너뜀 */ }
      }
      const texts = await vault.readTexts(rest);
      if (!same()) return;
      for (const [i, p] of rest.entries()) if (typeof texts[i] === "string") seeOuter(p, texts[i]);
      if (!same()) return;
    } else {
      for (const p of changed) {
        try { const [text, bytes] = await readSeen(p); if (!same()) return; seeOuter(p, text, bytes); } catch { /* 건너뜀 */ }
      }
    }
  } finally { for (const saw of saws.values()) saw(); } // 읽기가 끝나면(실패·중단도) 다시 읽기가 기다리지 않게 푼다
  renderSide();
  renderRight();
  refreshDbViews();
  for (const p of changed) if (S.docs.has(p)) await reloadDoc(p); // 열린 노트는 바깥 판을 받거나(저장 안 된 편집이 있으면 합침·충돌 사본) 다음 저장이 덮지 않게
}

// ---------- 틀:왼쪽 아이콘 띠 · 왼쪽 칸 · 탭과 글 화면 · 오른쪽 칸 · 상태 ----------
let shell, sideEl, mainEl, rightEl, statusEl, tabbarEl, viewHost;

function closeVaultView() {
  destroyView();
  shell = null;
}

/** 아이콘 단추(이름은 title·aria-label 로) */
function iconBtn(ic, label, fn, attrs = {}) {
  return h("button", { type: "button", class: "ib", title: label, "aria-label": label, on: fn ? { click: fn } : undefined, ...attrs }, icon(ic));
}

function renderShell() {
  destroyView();
  const ribbon = h("nav", { class: "ribbon", "aria-label": "빠른 단추" },
    h("div", { class: "ribbon-top" }, iconBtn("panel-left", "왼쪽 칸 접기·펴기", toggleSide)),
    iconBtn("home", "홈", openHome, { data: { act: "home" } }),
    iconBtn("quick", "빠른 이동 (Ctrl+O)", quickSwitcher),
    iconBtn("graph", "그래프 보기", openGraphTab),
    iconBtn("canvas", "새 캔버스", () => newCanvas()),
    iconBtn("base", "새 베이스(DB 보기)", () => newBase()),
    iconBtn("command", "명령 (Ctrl+Shift+P)", commandPalette),
    iconBtn("sync", "동기화", () => showSide("sync")));

  const sideTab = (view, ic, label) => iconBtn(ic, label, () => showSide(view), { "aria-pressed": String(S.ws.side === view), data: { view } });
  sideEl = h("div", { class: "side-body" });
  const side = h("aside", { class: "side", "aria-label": "왼쪽 칸" },
    h("div", { class: "pane-head side-tabs", role: "group", "aria-label": "왼쪽 칸 고르기" },
      sideTab("files", "folder", "파일 탐색기"), sideTab("search", "search", "찾기 (Ctrl+Shift+F)"), sideTab("bookmarks", "bookmark", "책갈피")),
    sideEl,
    h("div", { class: "side-foot" },
      h("button", { type: "button", class: "vault-switch", title: "볼트 바꾸기", on: { click: (e) => vaultMenu(e.currentTarget) } }, icon("expand"), h("span", { class: "name", text: S.meta ? S.meta.name : "" })),
      iconBtn("help", "도움말·단축키", helpDialog), iconBtn("settings", "설정", openSettings)),
    resizer("left"));

  mainEl = h("main", { class: "main" }, buildPanes()); // 칸마다 탭 줄(새 탭·탭 목록·오른쪽 칸 접기)+보기 자리 — web/js/panes/
  rightEl = h("aside", { class: "right", "aria-label": "오른쪽 칸" });
  statusEl = h("footer", { class: "status" });
  const scrim = h("div", { class: "scrim", on: { click: closeDrawers } });
  shell = h("div", { class: "shell" + (S.ws.hideSide ? " no-side" : "") + (S.ws.hideRight ? " no-right" : "") }, ribbon, side, mainEl, h("div", { class: "right-wrap" }, resizer("right"), rightEl), statusEl, scrim);
  if (S.ws.leftW) shell.style.setProperty("--left-w", S.ws.leftW + "px");
  if (S.ws.rightW) shell.style.setProperty("--right-w", S.ws.rightW + "px");
  appEl.replaceChildren(shell);
  renderSide();
  renderRight();
  renderTabs();
  if (S.ws.active >= 0) paneShowAll(); // 나눈 칸 모두 그리고 마지막에 초점 칸
  else viewHost.replaceChildren(newTabView(null));
  updateStatus();
}

/** 칸 사이를 끌어 폭 바꾸기 — 폭은 이 기기 배치(workspace.json)에 기억 */
function resizer(which) {
  const el = h("div", { class: "resizer " + which, role: "separator", "aria-orientation": "vertical", "aria-label": which === "left" ? "왼쪽 칸 폭" : "오른쪽 칸 폭", tabindex: "0" });
  const css = getComputedStyle(root);
  const min = parseFloat(css.getPropertyValue("--pane-min")) || 180;
  const max = parseFloat(css.getPropertyValue("--pane-max")) || 560;
  const cur = () => parseFloat(getComputedStyle(shell).getPropertyValue(which === "left" ? "--left-w" : "--right-w")) || 260;
  const set = (w) => {
    w = Math.round(Math.max(min, Math.min(max, w)));
    shell.style.setProperty(which === "left" ? "--left-w" : "--right-w", w + "px");
    if (which === "left") S.ws.leftW = w; else S.ws.rightW = w;
  };
  el.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const x0 = e.clientX, w0 = cur();
    el.setPointerCapture(e.pointerId);
    el.parentElement.style.setProperty("--freeze-w", el.parentElement.clientWidth + "px");
    shell.classList.add("resizing");
    // 끄는 동안은 칸 줄(grid) 한 값만 바꾼다 — --left-w 를 바꾸면 그 아래 모든 요소의 스타일을 다시 계산한다.
    // 옵시디언도 끄는 동안 칸 폭만 직접 바꾸고 나머지는 놓을 때 한다. 놓으면 변수에 적고 줄 값은 걷는다.
    const cols = getComputedStyle(shell).gridTemplateColumns.split(" ");
    const at = which === "left" ? 1 : 3;
    let raf = 0, lastX = x0, w = w0;
    const drag = () => {
      const nw = Math.round(Math.max(min, Math.min(max, which === "left" ? w0 + (lastX - x0) : w0 - (lastX - x0))));
      if (nw === w && shell.style.gridTemplateColumns) return; // 한도에 닿았거나 같은 폭이면 줄을 다시 쓰지 않는다
      w = nw;
      if (cols.length !== 4) return set(w); // 좁은 창 배치(칸이 떠 있음)는 줄이 넷이 아니다
      cols[at] = w + "px"; cols[2] = "minmax(0, 1fr)";
      shell.style.gridTemplateColumns = cols.join(" ");
    };
    const move = (ev) => { lastX = ev.clientX; if (!raf) raf = requestAnimationFrame(() => { raf = 0; drag(); }); };
    const up = () => { if (raf) { cancelAnimationFrame(raf); raf = 0; } drag(); set(w); shell.style.gridTemplateColumns = ""; el.removeEventListener("pointermove", move); el.removeEventListener("pointerup", up); shell.classList.remove("resizing"); saveWorkspace(); redrawGraphs(); };
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
  });
  el.addEventListener("dblclick", () => { shell.style.removeProperty(which === "left" ? "--left-w" : "--right-w"); if (which === "left") delete S.ws.leftW; else delete S.ws.rightW; saveWorkspace(); });
  el.addEventListener("keydown", (e) => {
    const d = e.key === "ArrowLeft" ? -16 : e.key === "ArrowRight" ? 16 : 0;
    if (d) { e.preventDefault(); set(cur() + (which === "left" ? d : -d)); saveWorkspace(); }
  });
  return el;
}

function toggleSide() {
  if (!shell) return;
  if (isNarrow()) { const on = !shell.classList.contains("show-side"); closeDrawers(); shell.classList.toggle("show-side", on); if (on) slideIn(sideEl.parentElement, "slide-left"); return; }
  S.ws.hideSide = !S.ws.hideSide; saveWorkspace();
  foldColumn(sideEl.parentElement, "no-side", !!S.ws.hideSide, "slide-left");
}
/** 칸이 나타날 때 옆에서 은은히 들어온다(transform·opacity 만 — 줄 폭 값은 바로 바뀐다). 끝나면 속성을 걷어 다시 틀 수 있게 */
function slideIn(el, kind) {
  if (!el) return;
  el.dataset.motion = kind;
  el.addEventListener("animationend", function done(e) { if (e.target !== el) return; delete el.dataset.motion; el.removeEventListener("animationend", done); });
}
/** 칸 접기: 접을 때는 내용이 먼저 나가고 줄 폭이 바뀌며, 펼 때는 폭이 바뀐 뒤 내용이 들어온다 */
function foldColumn(el, cls, fold, kind) {
  if (!fold) { delete el.dataset.state; shell.classList.remove(cls); slideIn(el, kind); return; } // 접는 중에 다시 펴면 접기를 취소
  if (el.dataset.state === "leaving") return; // 접는 중
  el.dataset.motion = kind; el.dataset.state = "leaving";
  const name = getComputedStyle(el).animationName;
  if (!name || name === "none") { delete el.dataset.motion; delete el.dataset.state; shell.classList.add(cls); return; }
  let fin = false;
  const end = () => { if (fin) return; fin = true; if (el.dataset.state !== "leaving") return; delete el.dataset.motion; delete el.dataset.state; shell.classList.add(cls); };
  el.addEventListener("animationend", (e) => { if (e.target === el) end(); });
  setTimeout(end, 220);
}
function toggleRight() {
  if (!shell) return;
  const wrap = rightEl.parentElement;
  if (isNarrow()) { const on = !shell.classList.contains("show-right"); closeDrawers(); shell.classList.toggle("show-right", on); if (on) slideIn(wrap, "slide-right"); return; }
  S.ws.hideRight = !S.ws.hideRight; saveWorkspace();
  foldColumn(wrap, "no-right", !!S.ws.hideRight, "slide-right");
  if (!S.ws.hideRight) renderRight();
}
/** 좁은 화면에서 겹쳐 띄운 칸 닫기 */
function closeDrawers() { if (shell) shell.classList.remove("show-side", "show-right"); }

function vaultMenu(anchor) {
  kvAll("vaults").catch(() => []).then((all) => {
    const vaults = all.map(([, v]) => v).sort((a, b) => (b.opened || 0) - (a.opened || 0));
    const r = anchor.getBoundingClientRect();
    contextMenu(r.left, r.top - 8 - (vaults.length + 3) * 32, [
      { header: "볼트" },
      ...vaults.map((v) => ({ label: v.name, icon: v.kind !== "idb" ? "folder" : "lock", checked: S.meta && v.id === S.meta.id, run: () => { if (!S.meta || v.id !== S.meta.id) flushAll().then(() => openVault(v)).catch((e) => toast(e.message, "err")); } })),
      "-", { label: "볼트 관리(다른 볼트 열기·만들기)", icon: "folder-open", run: startScreen },
    ]);
  });
}

function helpDialog() {
  const keys = [["Ctrl+O", "빠른 이동"], ["Ctrl+P", "찾기(최근·본문 미리보기, > 로 명령)"], ["Ctrl+Shift+P", "명령"], ["Ctrl+N", "새 노트"], ["Ctrl+T", "새 탭"], ["Ctrl+W", "탭 닫기"], ["Ctrl+Tab", "다음 탭"], ["Ctrl+E", "원문 보기 켜기·끄기"],
    ["Ctrl+Shift+F", "볼트에서 찾기"], ["Alt+←·→", "뒤로·앞으로"], ["Ctrl+클릭", "[[링크]] 따라가기(원문)"], ["F2", "이름 바꾸기(탐색기)"], ["Alt+↑·↓", "페이지 순서 한 칸씩(직접 순서)"], ["Esc", "창·메뉴 닫기"]];
  const body = h("div", { class: "help" },
    h("p", { class: "muted", text: "마크다운 폴더를 볼트로 쓰는 노트 앱이에요. [[이름]] 으로 노트를 잇고, #태그 로 모아요." }),
    h("div", { class: "keys" }, ...keys.flatMap(([k, v]) => [h("span", { class: "kbd", text: k }), h("span", { text: v })])),
    h("p", { class: "small muted", text: "아이콘: Lucide(ISC) · 편집기: CodeMirror 6(MIT)" }));
  dialog({ title: "도움말", body });
}

function tabListMenu(anchor) {
  const r = anchor.getBoundingClientRect();
  contextMenu(r.right - 240, r.bottom + 4, [
    ...S.ws.tabs.map((t, i) => ({ label: tabLabel(t), icon: tabIcon(t), checked: i === S.ws.active, run: () => showTab(i) })),
    "-", { label: "새 탭", icon: "plus", hint: "Ctrl+T", run: newTab },
    { label: "다른 탭 모두 닫기", icon: "x", disabled: !othersToClose(S.ws.tabs, S.ws.tabs[S.ws.active], sameP).length, run: closeOtherTabs },
  ]);
}

let lastCount = { text: null, path: null, counts: "" }; // 같은 글이면 다시 세지 않는다(동기화 진행 다시 그리기 때 큰 노트 전체 세기가 입력을 늦춤, 실측)
const COUNT_NOW_MAX = 100000;
function countWords(t, path) {
  const wc = wordCount(t);
  lastCount = { text: t, path, counts: `낱말 ${wc.words.toLocaleString()} · 글자 ${wc.chars.toLocaleString()}` };
}
const recountLater = debounce(() => {
  const v = S.view, t = v && v.kind === "note" ? S.docs.get(v.path)?.text : null;
  if (typeof t === "string" && lastCount.text !== t) { countWords(t, v.path); updateStatus(); }
}, 400);
function updateStatus() {
  if (!statusEl) return;
  const v = S.view;
  let counts = "";
  if (v && v.kind === "note") {
    const t = S.docs.get(v.path)?.text ?? "";
    // 큰 노트(10만 자 넘음)는 입력이 멈춘 뒤에 센다 — 1 MB 노트에서 키마다 18 ms(5 MB 82 ms, node 실측)
    if (lastCount.text !== t && (t.length <= COUNT_NOW_MAX || lastCount.path !== v.path)) countWords(t, v.path);
    else if (lastCount.text !== t) recountLater();
    counts = lastCount.counts;
  }
  const doc = v && S.docs.get(v.path);
  const saveState = doc ? (doc.dirty ? "저장 기다리는 중" : "저장됨") : "";
  const prog = S.syncing ? syncProgressText(S.syncProgress) : ""; // 파일 수·조각 진행(sync.js onProgress, 250ms 묶음)
  const syncState = S.syncing ? "동기화 중…" + (prog ? " " + prog : "") : S.sync ? (S.lastSync ? "동기화 " + fmtTime(S.lastSync) : "동기화 준비됨") : "동기화 꺼짐";
  const syncIc = S.syncing ? "loader" : S.sync ? "synced" : "sync-off";
  S.tray?.tooltip(prog ? "ErgoNote · 동기화 중 " + prog : "ErgoNote"); // 트레이 툴팁(같은 글이면 안 보냄)
  // 상태줄은 늘 보이는 표시라 알림이 아니다 — 칸(저장·글자 수·동기화 진행·단추)은 한 번 짓고 바뀐 글·아이콘만 고친다(동기화 중 250ms 마다 다시 짓던 것)
  const sb = statusBits.root === statusEl ? statusBits : (statusBits = { root: statusEl, save: h("span"), counts: h("span", { class: "num" }), prog: h("span", { class: "num st-sync-prog" }), wait: h("span", { class: "num st-wait" }), btn: null, ic: "" });
  const setText = (el, t) => { if (el.textContent !== t) el.textContent = t; };
  setText(sb.save, saveState); sb.save.className = "st-save" + (doc && doc.dirty ? " dirty" : "");
  setText(sb.counts, counts);
  setText(sb.prog, prog ? "동기화 중 " + prog : "");
  setText(sb.wait, S.busy || "");
  if (!sb.btn) sb.btn = h("button", { type: "button", class: "st-sync", on: { click: () => showSide("sync") } });
  if (sb.ic !== syncIc) { sb.btn.className = "st-sync " + syncIc; sb.btn.replaceChildren(icon(syncIc)); sb.ic = syncIc; }
  sb.btn.title = syncState + " — 눌러서 동기화 칸 열기"; sb.btn.setAttribute("aria-label", syncState);
  const want = [saveState ? sb.save : null, counts ? sb.counts : null, prog ? sb.prog : null, S.busy ? sb.wait : null, sb.btn].filter(Boolean);
  if (want.length !== statusEl.children.length || want.some((n, i) => statusEl.children[i] !== n)) statusEl.replaceChildren(...want);
}
let statusBits = { root: null };
/** 1초 넘게 걸리는 동작만 상태줄에 '…중' 을 보인다(1초 안에 끝나면 표시 없음). 끝나면 돌려받은 함수를 부른다 */
function waitAfter(label, ms = 1000) {
  let on = false;
  const t = setTimeout(() => { on = true; S.busy = label; updateStatus(); }, ms);
  return () => { clearTimeout(t); if (on) { S.busy = ""; updateStatus(); } };
}

// ---------- 왼쪽 칸 ----------
function showSide(view) {
  S.ws.side = view; S.ws.hideSide = false;
  if (shell) {
    const hidden = shell.classList.contains("no-side") || (isNarrow() && !shell.classList.contains("show-side"));
    shell.classList.remove("no-side");
    if (isNarrow()) { closeDrawers(); shell.classList.add("show-side"); }
    if (hidden) slideIn(sideEl.parentElement, "slide-left");
    for (const b of shell.querySelectorAll(".side-tabs .ib[data-view]")) b.setAttribute("aria-pressed", String(b.dataset.view === view));
  }
  saveWorkspace();
  renderSide(true);
}

/** focus: 사용자가 이 칸을 열었다(찾기 입력에 초점). 저장·동기화 뒤 다시 그릴 때는 초점을 옮기지 않는다 */
function renderSide(focus = false) {
  if (!sideEl) return;
  const v = S.ws.side;
  if (v === "hidden") return renderHiddenPages();
  if (v === "search") return renderSearch(focus);
  if (v === "bookmarks") return renderBookmarks();
  if (v === "sync") return renderSync();
  renderFiles();
}

/** 칸 안 작은 제목(동기화 칸 등) */
function paneHead(title, ...actions) {
  return h("div", { class: "pane-title" }, h("h2", { text: title }), ...actions);
}
/** 칸 머리 아래 도구 아이콘 줄 */
function toolRow(...kids) {
  return h("div", { class: "tool-row" }, ...kids);
}

function buildTree() {
  const rootNode = { name: "", path: "", folders: new Map(), files: [] };
  const ensure = (p) => {
    let n = rootNode;
    if (!p) return n;
    let acc = "";
    for (const part of p.split("/")) {
      acc = acc ? acc + "/" + part : part;
      if (!n.folders.has(part)) n.folders.set(part, { name: part, path: acc, folders: new Map(), files: [] });
      n = n.folders.get(part);
    }
    return n;
  };
  const hidden = (p) => !S.settings.showHidden && HIDDEN_TOP.has(p.split("/")[0]);
  for (const f of S.index.folders || []) if (!hidden(f)) ensure(f);
  for (const p of S.index.files.keys()) if (!hidden(p)) ensure(dirname(p)).files.push(p);
  return rootNode;
}

const SORTS = [["name", "이름 (가→하)"], ["name-desc", "이름 (하→가)"], ["mtime", "고친 시각 (새것부터)"], ["mtime-old", "고친 시각 (옛것부터)"], [MANUAL, "직접 순서 (끌어서·Alt+↑↓)"]];

// ---------- 페이지 목록 직접 순서(사용자 2026-10-24 "페이지목록 정렬에 사용자 설정대로 추가") — 순서 계산은 pages/order.js ----------
// 저장: .odyssey/order.json(볼트 설정 폴더, 노트 파일은 안 건드림, 기기끼리 동기화). 정렬 고른 값은 이 기기 workspace.json sort.
const isManual = () => S.ws.sort === MANUAL;
const treeHidden = (p) => !S.settings.showHidden && HIDDEN_TOP.has(p.split("/")[0]);
async function loadOrder() {
  S.orderLost = false; // 있는데 못 읽은 order.json 을 이 순서로 덮어쓰지 않게(다른 폴더 순서가 사라짐) — 다음 다시 읽기가 성공하면 풀린다
  S.order = normalizeOrder(await readJson(ORDER_PATH, false, () => { S.orderLost = true; }));
  S.orderMtime = S.index.files.get(ORDER_PATH)?.mtime || 0;
}
async function saveOrder() {
  // 다음 refreshFiles 가 바뀐 시각을 보고 다시 읽어도 같은 내용이다
  try {
    if (S.orderLost) throw new Error("직접 순서 파일(.odyssey/order.json)을 읽지 못해 덮어쓰지 않았어요. 원문을 확인해 주세요.");
    await S.vault.writeText(ORDER_PATH, orderText(S.order));
  }
  catch (e) { toast("순서를 저장하지 못했어요: " + e.message, "err"); throw e; }
}
/** 직접 순서로 본 나무에서 그 폴더의 보이는 순서(이름) */
function folderNames(dir) {
  const nodes = buildPageTree([...S.index.files.keys()], S.index.folders || [], { hidden: treeHidden, orderOf: (d) => S.order.folders[d] || null });
  return treeDirs(nodes).get(dir) || [];
}
/** 직접 순서로 바꾸기: 처음이면 지금 보이는 순서를 그대로 출발점으로 */
async function startManual() {
  if (isManual()) return;
  const files = [...S.index.files.keys()], folders = S.index.folders || [];
  const cur = treeDirs(buildPageTree(files, folders, { hidden: treeHidden, sortFiles, folderDesc: S.ws.sort === "name-desc" }));
  const base = treeDirs(buildPageTree(files, folders, { hidden: treeHidden }));
  S.order = seedOrder(S.order, cur, base);
  S.ws.sort = MANUAL;
  saveWorkspace();
  await saveOrder();
  renderFiles();
}
/** 이름·시각 정렬에서 줄 사이에 놓거나 Alt+↑↓ 하면 묻는다(DB 행 끌기와 같은 손버릇). 돌려줌: 직접 순서로 바꿨는지 */
async function askManual() {
  if (isManual()) return true;
  const ok = await confirmPlain("직접 순서로 바꾸기", "지금 페이지 목록은 이름·시각으로 정렬돼 있어요. 직접 순서로 바꾸고 놓은 자리에 둘까요? 지금 보이는 순서에서 시작해요.", "직접 순서로");
  if (ok) await startManual();
  return ok;
}
/** 직접 순서일 때 dir 폴더의 names 를 target 앞·뒤(target null = 맨 끝)로 옮겨 저장 */
async function placeInFolder(dir, names, target = null, after = false) {
  if (!isManual() || !names.length) return false;
  const cur = folderNames(dir);
  const next = placeNames(cur, names.filter((n) => cur.includes(n)), target, after);
  if (next.join("\n") === cur.join("\n")) return false;
  S.order = setFolder(S.order, dir, next);
  await saveOrder();
  return true;
}
/** 새로 만든 것 자리: after 가 같은 폴더에 있으면 그 바로 아래, 아니면 맨 끝 */
async function placeNew(path, after = null) {
  if (!isManual() || !path) return;
  const dir = dirname(path);
  await placeInFolder(dir, [basename(path)], after && dirname(after) === dir ? basename(after) : null, true);
}
/** 줄 사이에 놓기(직접 순서): 같은 폴더면 순서만, 다른 폴더면 옮기고 그 자리에. copy = Ctrl 누르고 놓기 */
async function dropBetween(paths, target, after, copy = false) {
  const folder = dirname(target);
  const tops = topLevel(paths, isFolderPath);
  if (!copy && tops.includes(target)) return;
  const before = cloneOrder(S.order);
  let finals = [];
  let recorded = false;
  if (copy) {
    const created = await copyPaths(tops, folder);
    finals = created.filter((p) => dirname(p) === folder && !created.some((q) => q !== p && isNote(q) && subFolderOf(q) === p));
    recorded = created.length > 0;
  } else {
    const others = tops.filter((p) => dirname(p) !== folder);
    const done = others.length ? await movePaths(others, folder, { place: false }) : [];
    recorded = done.length > 0;
    finals = tops.map((p) => (dirname(p) === folder ? p : done.find((m) => m.from === p)?.to)).filter(Boolean);
  }
  if (!finals.length) return;
  await placeInFolder(folder, finals.map(basename), basename(target), after);
  if (!recorded) TS.undo = pushUndo(TS.undo, { kind: "order", order: before });
  setTreeSel({ sel: new Set(finals), anchor: finals[0], focus: finals[0] });
  renderFiles();
  if (!recorded) toast("순서를 바꿨어요. 되돌리려면 Ctrl+Z.", "ok");
}
/** Alt+↑·↓: 고른 줄(초점 줄과 같은 폴더)을 한 칸씩 */
async function nudgeSelected(delta) {
  if (!(await askManual())) return;
  const focus = TS.st.focus;
  if (!focus || !treeHas(focus)) return;
  const dir = dirname(focus);
  const moving = topLevel(treeSelected(), isFolderPath).filter((p) => dirname(p) === dir).map(basename);
  if (!moving.length) moving.push(basename(focus));
  const cur = folderNames(dir);
  const next = nudgeNames(cur, moving, delta);
  if (next.join("\n") === cur.join("\n")) return;
  const before = cloneOrder(S.order);
  S.order = setFolder(S.order, dir, next);
  TS.undo = pushUndo(TS.undo, { kind: "order", order: before });
  await saveOrder();
  renderFiles();
  applyTreeSel(true);
}
function sortFiles(paths) {
  const by = S.ws.sort || "name";
  const name = (p) => basename(p);
  const mt = (p) => S.index.files.get(p)?.mtime || 0;
  const out = [...paths];
  if (by === "name-desc") out.sort((a, b) => name(b).localeCompare(name(a)));
  else if (by === "mtime") out.sort((a, b) => mt(b) - mt(a) || name(a).localeCompare(name(b)));
  else if (by === "mtime-old") out.sort((a, b) => mt(a) - mt(b) || name(a).localeCompare(name(b)));
  else out.sort((a, b) => name(a).localeCompare(name(b)));
  return out;
}

function renderFiles() {
  const activePath = S.view && S.view.path;
  const anyOpen = Object.values(S.ws.open || {}).some(Boolean);
  const hadFocus = !!(sideEl && document.activeElement && sideEl.contains(document.activeElement) && document.activeElement.closest(".page-list"));
  const prevTop = sideEl?.querySelector(".tree-body")?.scrollTop || 0; // 다시 그려도 스크롤 자리 그대로(전에는 감시·동기화마다 맨 위로)
  // 3차 A: 노션식 페이지 나무('가.md' 의 하위 = '가/' 폴더, 위 즐겨찾기·아래 전체) — pages/views.js
  const body = h("div", { class: "pane-body tree-body" }, renderPageTree({
    activePath, sortFiles, folderDesc: S.ws.sort === "name-desc",
    view: S.ws.view, fileInfo: (p) => S.index.files.get(p), thumbUrl: cardCoverUrl,
    hidden: (p) => treeHidden(p) || userHidden(p), // 목록에서 숨긴 페이지도 뺀다(사용자 2026-10-25)
    orderOf: isManual() ? (dir) => S.order.folders[dir] || null : null,
    isOpen: (folder) => !!S.ws.open[folder],
    // shortcut: 나무를 다시 그릴 때만 새로 봄(저장·동기화·감시 뒤) — 키마다 바꾸려면 상태줄처럼 따로 고침
    syncMark: S.sync ? (p) => fileSyncMark(p, S.index.files.get(p), S.sync.state.files[p], S.sync.api.bigFiles, S.sync.area, S.sync.padSkip) : null,
    onToggle: (folder, open) => { S.ws.open[folder] = open; saveWorkspace(); renderFiles(); },
    onOpen: (p) => openFile(p),
    onAdd: (n) => (n.kind === "page" ? newSubpage(n.path) : newNote(n.path)),
    onMore: (n, x, y) => { const it = body.querySelector(`.tree-item[data-path="${CSS.escape(n.path)}"]`); if (it) it.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y })); },
    // 파일 탐색기 방식 고르기: 그냥 누르면 하나 고르고 연다, Ctrl·Shift 는 고르기만
    onPick: (n, e) => {
      const ctrl = e.ctrlKey || e.metaKey, shift = e.shiftKey;
      setTreeSel(clickSelect(TS.st, treeOrder(), n.path, { ctrl, shift }));
      return !(ctrl || shift);
    },
  }));
  if (!S.index.files.size) body.append(h("div", { class: "empty", text: "아직 노트가 없어요. 위의 새 노트 단추로 만들어 보세요." }));
  const nHidden = hiddenLive().length;
  if (nHidden) body.append(h("button", { type: "button", class: "tree-hidden-link", title: "숨긴 페이지만 따로 보기", on: { click: () => showSide("hidden") } }, icon("eye"), `숨긴 항목 ${nHidden}개`));
  sideEl.replaceChildren(toolRow(
    iconBtn("new-note", "새 노트 (Ctrl+N)", () => newNote()),
    iconBtn("folder-plus", "새 폴더", () => newFolder()),
    iconBtn("sort", "정렬", (e) => {
      const r = e.currentTarget.getBoundingClientRect();
      contextMenu(r.left, r.bottom + 4, SORTS.map(([k, label]) => ({ label, checked: (S.ws.sort || "name") === k, run: () => { if (k === MANUAL) { startManual(); return; } S.ws.sort = k; saveWorkspace(); renderFiles(); } })));
    }),
    iconBtn("outline", "보기 (목록·자세히·큰 아이콘)", (e) => {
      const r = e.currentTarget.getBoundingClientRect();
      contextMenu(r.left, r.bottom + 4, TREE_VIEWS.map(([k, label]) => ({ label, checked: (S.ws.view || "list") === k, run: () => { S.ws.view = k; saveWorkspace(); renderFiles(); } })));
    }),
    iconBtn("locate", "지금 파일 찾아 보이기", revealActive),
    iconBtn(anyOpen ? "collapse" : "expand", anyOpen ? "모두 접기" : "모두 펴기", () => {
      if (anyOpen) S.ws.open = {};
      else for (const f of S.index.folders || []) S.ws.open[f] = true;
      saveWorkspace(); renderFiles();
    })), body);
  body.scrollTop = prevTop;
  body.addEventListener("scroll", () => showNearRows(body), { passive: true }); // 큰 폴더: 끝에 가까워지면 다음 300줄
  const act = body.querySelector(".tree-item.active");
  if (act && S._reveal) { S._reveal = false; act.scrollIntoView({ block: "center" }); }
  TS.st = pruneSel(TS.st, treeHas);
  applyTreeSel(hadFocus);
  // 우클릭: 고른 여러 개에 함께(고르지 않은 줄을 누르면 그 줄만 고른다)
  body.addEventListener("contextmenu", (e) => {
    const item = e.target.closest(".tree-item");
    e.preventDefault();
    const inList = !!(item && item.closest(".page-list"));
    if (inList && !TS.st.sel.has(item.dataset.path)) setTreeSel(clickSelect(TS.st, treeOrder(), item.dataset.path));
    if (!item && !(e.ctrlKey || e.metaKey)) setTreeSel(emptySel());
    const many = inList ? treeSelected() : [];
    if (many.length > 1) { contextMenu(e.clientX, e.clientY, treeMultiMenu(many)); return; }
    const p = item ? item.dataset.path : "";
    const isFolder = item ? item.dataset.kind === "folder" : true;
    const folder = isFolder ? p : dirname(p);
    const items = [
      ...(item && !isFolder && isNote(p) ? [{ label: "하위 페이지 추가", icon: "plus", run: () => newSubpage(p) }] : []),
      { label: "새 노트", icon: "new-note", run: () => newNote(folder, undefined, undefined, { after: item && !isFolder ? p : null }) },
      { label: "새 폴더", icon: "folder-plus", run: () => newFolder(folder) },
      { label: "새 캔버스", icon: "canvas", run: () => newCanvas(folder) },
    ];
    if (item && !isFolder) items.unshift({ label: "열기", icon: "file", run: () => openFile(p) }, "-");
    if (item) items.push("-",
      ...(isFolder ? [] : [{ label: "새 탭에서 열기", icon: "plus", run: () => openFile(p, { newTab: true }) }, { label: "옆 칸에 열기", icon: "panel-right", run: () => openBeside([p]) }, { label: isBookmarked(p) ? "책갈피에서 빼기" : "책갈피에 넣기", icon: "bookmark", run: () => toggleBookmark(p) }]),
      { label: "이름 바꾸기", icon: "rename", hint: "F2", run: () => renamePrompt(p) },
      ...(inList ? treeEditItems([p]) : []),
      { label: "목록에서 숨기기", icon: "eye", run: () => hidePages([p], true) },
      ...(isFolder ? [] : [{ label: "링크 복사", icon: "link", run: () => copyLink(p) }]),
      { label: "경로 복사", icon: "copy", run: () => copyText(p, "경로를 복사했어요.") },
      ...(isFolder ? [] : [{ label: "파일 복구(이 기기 스냅샷)", icon: "history", run: () => snapshotDialog(p) }, { label: "서버 판 기록", icon: "history", run: () => serverHistoryDialog(p) }]),
      "-", { label: "휴지통으로", icon: "trash", danger: true, hint: "Delete", run: () => trashPaths([p]) });
    else items.push(...treePasteItems(""));
    contextMenu(e.clientX, e.clientY, items);
  });
  // 끌어 옮기기: 고른 것 모두, Ctrl 누르고 놓으면 복사, Esc 는 브라우저가 끌기를 취소(dragend)
  const clearDrop = () => {
    body.querySelectorAll(".drop, .drop-before, .drop-after").forEach((x) => x.classList.remove("drop", "drop-before", "drop-after"));
    body.classList.remove("drop-root");
  };
  const dropAt = (e) => {
    const it = e.target.closest(".page-list .page-row");
    if (!it) return e.target.closest(".tree-section, .page-list, .tree-body") && !e.target.closest(".tree-item") ? { el: null, pos: "inside", folder: "" } : null;
    const r = it.getBoundingClientRect();
    const isF = it.dataset.kind === "folder";
    const pos = dropPos(r.top, r.height, e.clientY, isF || isNote(it.dataset.path));
    return { el: it, pos, folder: dropFolder(it.dataset.path, isF, pos) };
  };
  body.addEventListener("dragstart", (e) => {
    const it = e.target.closest(".tree-item");
    if (!it) return;
    let paths = [it.dataset.path];
    if (it.closest(".page-list")) {
      if (!TS.st.sel.has(it.dataset.path)) setTreeSel(clickSelect(TS.st, treeOrder(), it.dataset.path));
      paths = treeSelected();
    }
    e.dataTransfer.effectAllowed = "copyMove";
    e.dataTransfer.setData("text/x-odyssey-path", paths[0]);
    e.dataTransfer.setData("text/x-odyssey-paths", JSON.stringify(paths));
  });
  body.addEventListener("dragover", (e) => {
    const os = e.dataTransfer.types.includes("Files"); // Windows 탐색기 등 밖에서 끌어 온 파일
    if (!os && !e.dataTransfer.types.includes("text/x-odyssey-path")) return;
    const t = dropAt(e);
    clearDrop();
    if (!t) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = os || e.ctrlKey || e.metaKey ? "copy" : "move";
    if (t.el) t.el.classList.add(t.pos === "inside" ? "drop" : "drop-" + t.pos);
    else body.classList.add("drop-root");
  });
  body.addEventListener("dragleave", (e) => { if (!e.relatedTarget || !body.contains(e.relatedTarget)) clearDrop(); });
  body.addEventListener("dragend", clearDrop);
  body.addEventListener("drop", async (e) => {
    e.preventDefault();
    clearDrop();
    const t = dropAt(e);
    if (!t) return;
    if (e.dataTransfer.types.includes("Files")) {
      // shortcut: 폴더는 건너뜀(안 파일까지는 webkitGetAsEntry 재귀가 필요), 요청이 오면 늘린다
      const files = [...e.dataTransfer.items].filter((i) => i.kind === "file" && !i.webkitGetAsEntry?.()?.isDirectory).map((i) => i.getAsFile()).filter(Boolean);
      const dirs = [...e.dataTransfer.items].filter((i) => i.kind === "file").length - files.length;
      if (files.length) await importDropped(files, t.folder);
      if (dirs) toast(`폴더 ${dirs}개는 건너뛰었어요(파일만 넣어요).`, "warn");
      return;
    }
    let paths = null;
    try { paths = JSON.parse(e.dataTransfer.getData("text/x-odyssey-paths") || "null"); } catch { paths = null; }
    if (!Array.isArray(paths)) { const one = e.dataTransfer.getData("text/x-odyssey-path"); paths = one ? [one] : []; }
    paths = paths.filter((p) => typeof p === "string" && treeHas(p));
    if (!paths.length) return;
    const copy = e.ctrlKey || e.metaKey;
    // 줄 위·아래 ¼ = 그 자리(직접 순서). 이름·시각 정렬이면 직접 순서로 바꿀지 묻고, 안 바꾸면 전처럼 그 폴더로만 옮긴다
    if (t.el && t.pos !== "inside" && (await askManual())) { await dropBetween(paths, t.el.dataset.path, t.pos === "after", copy); return; }
    if (copy) await copyPaths(paths, t.folder);
    else await movePaths(paths, t.folder);
  });
  // 빈 곳에서 끌어 사각형 고르기(Ctrl = 더하기), 빈 곳 누르기 = 풀기
  body.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.target.closest(".tree-item, button, input, a")) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const base = ctrl ? new Set(TS.st.sel) : null;
    const at = (cx, cy) => { const b = body.getBoundingClientRect(); return { x: cx - b.left - body.clientLeft + body.scrollLeft, y: cy - b.top - body.clientTop + body.scrollTop }; };
    const start = at(e.clientX, e.clientY);
    let box = null;
    e.preventDefault();
    const move = (ev) => {
      const cur = at(ev.clientX, ev.clientY);
      if (!box && Math.abs(cur.x - start.x) + Math.abs(cur.y - start.y) < 4) return;
      if (!box) { box = h("div", { class: "tree-marquee" }); body.append(box); }
      const x1 = Math.min(start.x, cur.x), y1 = Math.min(start.y, cur.y);
      box.style.left = x1 + "px"; box.style.top = y1 + "px";
      box.style.width = Math.abs(cur.x - start.x) + "px"; box.style.height = Math.abs(cur.y - start.y) + "px";
      const b = body.getBoundingClientRect();
      const toClient = (p) => ({ x: p.x + b.left + body.clientLeft - body.scrollLeft, y: p.y + b.top + body.clientTop - body.scrollTop });
      const s = toClient(start), c = toClient(cur);
      const rows = treeRows().map((r) => { const q = r.getBoundingClientRect(); return { path: r.dataset.path, left: q.left, right: q.right, top: q.top, bottom: q.bottom }; });
      const sel = marqueeSelect(rows, { x1: s.x, y1: s.y, x2: c.x, y2: c.y }, base);
      const order = treeOrder().filter((p) => sel.has(p));
      setTreeSel({ sel, anchor: order[0] ?? TS.st.anchor, focus: order[order.length - 1] ?? TS.st.focus });
    };
    const up = () => {
      document.removeEventListener("mousemove", move);
      document.removeEventListener("mouseup", up);
      if (box) { box.remove(); applyTreeSel(true); }
      else if (!ctrl) setTreeSel(emptySel());
    };
    document.addEventListener("mousemove", move);
    document.addEventListener("mouseup", up);
  });
  body.addEventListener("keydown", (e) => {
    const it = e.target.closest(".tree-item");
    if (!it) return;
    if (!it.closest(".page-list")) { // 즐겨찾기 줄: 하나씩
      if (e.key === "Enter") it.click();
      else if (e.key === "F2") renamePrompt(it.dataset.path);
      else if (e.key === "Delete") trashPaths([it.dataset.path]);
      return;
    }
    treeKey(e, it);
  });
}

// ---------- 페이지 나무 여러 개 고르기(파일 탐색기 방식, 사용자 2026-10-24) — 고르기 논리는 pages/select.js ----------
const TS = { st: emptySel(), clip: null, undo: [], typed: "", typedAt: 0 };
const treeRows = () => [...(sideEl ? sideEl.querySelectorAll(".page-list .page-row") : [])];
const treeOrder = () => treeRows().map((r) => r.dataset.path);
const treeRow = (p) => (sideEl && p ? sideEl.querySelector(`.page-list .page-row[data-path="${CSS.escape(p)}"]`) : null);
const isFolderPath = (p) => !S.index.files.has(p);
const treeHas = (p) => S.index.files.has(p) || (S.index.folders || []).includes(p);
/** 고른 것(보이는 순서, 접혀 안 보이는 것은 뒤에) — 없으면 초점 줄 */
function treeSelected() {
  const order = treeOrder();
  const sel = [...TS.st.sel];
  if (!sel.length) return TS.st.focus && treeHas(TS.st.focus) ? [TS.st.focus] : [];
  const pos = (p) => { const i = order.indexOf(p); return i < 0 ? order.length : i; };
  return sel.sort((a, b) => pos(a) - pos(b));
}
function setTreeSel(st, focusRow = false) { TS.st = st; applyTreeSel(focusRow); }
function applyTreeSel(focusRow = false) {
  const cut = TS.clip && TS.clip.mode === "cut" ? new Set(TS.clip.paths) : null;
  for (const r of treeRows()) {
    const on = TS.st.sel.has(r.dataset.path);
    r.classList.toggle("selected", on);
    r.setAttribute("aria-selected", String(on));
    r.classList.toggle("cut", !!cut && cut.has(r.dataset.path));
  }
  const c = sideEl && sideEl.querySelector(".tree-count");
  if (c) c.textContent = TS.st.sel.size ? `${TS.st.sel.size}개 고름` : "";
  if (focusRow) { const r = treeRow(TS.st.focus); if (r) { r.focus({ preventScroll: true }); r.scrollIntoView({ block: "nearest" }); } }
}

function treeKey(e, it) {
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key;
  // 끝으로·모두 고르기·글자로 찾기는 큰 폴더의 아직 안 그린 줄까지 본다
  if (k === "End" || (mod && k.toLowerCase() === "a") || (k.length === 1 && !mod && !e.altKey && k.trim())) showAllRows(sideEl);
  const order = treeOrder();
  if (TS.st.focus !== it.dataset.path) TS.st = { ...TS.st, focus: it.dataset.path, anchor: TS.st.anchor && order.includes(TS.st.anchor) ? TS.st.anchor : it.dataset.path }; // 키보드 초점 = 실제 초점 줄
  const focus = TS.st.focus;
  const row = treeRow(focus) || it;
  const stop = () => { e.preventDefault(); e.stopPropagation(); };
  if ((k === "ArrowUp" || k === "ArrowDown") && e.altKey && !mod && !e.shiftKey) { stop(); nudgeSelected(k === "ArrowUp" ? -1 : 1); } // 직접 순서 한 칸씩
  else if (["ArrowDown", "ArrowUp", "Home", "End", "PageUp", "PageDown"].includes(k) && !e.altKey) { stop(); setTreeSel(keySelect(TS.st, order, k, { ctrl: mod, shift: e.shiftKey }), true); }
  else if (k === " " && mod) { stop(); setTreeSel(toggleFocus(TS.st), true); }
  else if (k === " " && !isImeKeyEvent(e)) { stop(); setTreeSel(clickSelect(TS.st, order, focus, { shift: e.shiftKey }), true); }
  else if ((k === "ArrowRight" || k === "ArrowLeft") && !e.altKey && !mod) {
    stop();
    const kids = !!row.querySelector(".twist.has-kids");
    const open = row.getAttribute("aria-expanded") === "true";
    if (k === "ArrowRight") {
      if (kids && !open) { S.ws.open[row.dataset.sub] = true; saveWorkspace(); renderFiles(); }
      else if (kids && open) { const i = order.indexOf(focus); if (order[i + 1]) setTreeSel(clickSelect(TS.st, order, order[i + 1]), true); }
    } else if (kids && open) { S.ws.open[row.dataset.sub] = false; saveWorkspace(); renderFiles(); }
    else { const up = row.closest("li")?.parentElement?.closest("li")?.querySelector(":scope > .page-row"); if (up) setTreeSel(clickSelect(TS.st, order, up.dataset.path), true); }
  }
  else if (k === "Enter" && !mod) {
    stop();
    const list = treeSelected();
    if (list.length > 1) { for (const p of list) if (S.index.files.has(p)) openFile(p, { newTab: true }); }
    else row.click();
  }
  else if (k === "F2") { stop(); renamePrompt(focus); }
  else if (k === "Delete") { stop(); trashPaths(treeSelected()); }
  else if (mod && !e.shiftKey && k.toLowerCase() === "a") { stop(); setTreeSel(selectAll(TS.st, order), true); }
  else if (mod && !e.shiftKey && k.toLowerCase() === "c") { stop(); treeClip("copy"); }
  else if (mod && !e.shiftKey && k.toLowerCase() === "x") { stop(); treeClip("cut"); }
  else if (mod && !e.shiftKey && k.toLowerCase() === "v") { stop(); treePaste(pasteFolder()); }
  else if (mod && !e.shiftKey && k.toLowerCase() === "z") { stop(); treeUndo(); }
  else if (k === "Escape" && TS.clip) { stop(); TS.clip = null; applyTreeSel(); }
  else if (k.length === 1 && !mod && !e.altKey && !isImeKeyEvent(e) && k.trim()) {
    // 글자를 치면 그 글자로 시작하는 줄로(1초 안에 이어 치면 이어서 찾는다)
    stop();
    const now = Date.now();
    TS.typed = (now - TS.typedAt < 1000 ? TS.typed : "") + k;
    TS.typedAt = now;
    const nameOf = (p) => treeRow(p)?.querySelector(".name")?.textContent || basename(p);
    const hit = typeAhead(order, nameOf, focus, TS.typed);
    if (hit) setTreeSel(clickSelect(TS.st, order, hit), true);
  }
}

/** 붙여넣을 폴더: 고른 줄이 폴더면 그 안, 아니면 그 줄이 든 폴더(파일 탐색기와 같다) */
function pasteFolder() {
  const f = TS.st.focus && treeHas(TS.st.focus) ? TS.st.focus : null;
  if (!f) return "";
  return isFolderPath(f) ? f : dirname(f);
}
function treeClip(mode) {
  const paths = treeSelected();
  if (!paths.length) return;
  TS.clip = { mode, paths };
  applyTreeSel();
  toast(`${paths.length}개를 ${mode === "cut" ? "잘라 뒀어요" : "복사해 뒀어요"}. 붙일 곳에서 Ctrl+V 를 누르세요.`, "ok");
}
async function treePaste(folder) {
  const c = TS.clip;
  if (!c) return;
  const paths = c.paths.filter(treeHas);
  if (c.mode === "cut") { TS.clip = null; await movePaths(paths, folder); }
  else await copyPaths(paths, folder);
}
function treePasteItems(folder) {
  return TS.clip ? [{ label: `붙여넣기 (${TS.clip.paths.length}개)`, icon: "copy", hint: "Ctrl+V", run: () => treePaste(folder) }] : [];
}
/** 우클릭 공통: 복제·옮기기·잘라내기·복사·붙여넣기·되돌리기 */
function treeEditItems(list) {
  const one = list.length === 1 ? list[0] : null;
  return [
    { label: "복제", icon: "copy", run: () => duplicatePaths(list) },
    { label: "옮기기…", icon: "folder", run: () => moveDialog(list) },
    { label: "잘라내기", icon: "copy", hint: "Ctrl+X", run: () => { TS.clip = { mode: "cut", paths: list }; applyTreeSel(); } },
    { label: "복사", icon: "copy", hint: "Ctrl+C", run: () => { TS.clip = { mode: "copy", paths: list }; applyTreeSel(); } },
    ...treePasteItems(one ? (isFolderPath(one) ? one : dirname(one)) : pasteFolder()),
    ...(TS.undo.length ? [{ label: "되돌리기", icon: "undo", hint: "Ctrl+Z", run: () => treeUndo() }] : []),
  ];
}
function treeMultiMenu(list) {
  const files = list.filter((p) => S.index.files.has(p));
  return [
    { header: `${list.length}개 고름` },
    ...(files.length ? [{ label: `새 탭에서 열기 (${files.length}개)`, icon: "plus", run: () => { for (const p of files) openFile(p, { newTab: true }); } },
      { label: `옆 칸에 열기 (${files.length}개)`, icon: "panel-right", run: () => openBeside(files) }] : []),
    "-",
    ...treeEditItems(list),
    { label: `목록에서 숨기기 (${list.length}개)`, icon: "eye", run: () => hidePages(list, true) },
    "-", { label: `휴지통으로 (${list.length}개)`, icon: "trash", danger: true, hint: "Delete", run: () => trashPaths(list) },
  ];
}

/** 옮길 곳 고르기 창(폴더와 페이지 하위) → 옮기기 */
async function moveDialog(list) {
  const hidden = (p) => !S.settings.showHidden && HIDDEN_TOP.has(p.split("/")[0]);
  const opts = new Map([["", "(맨 위)"]]);
  for (const f of [...(S.index.folders || [])].sort()) if (!hidden(f)) opts.set(f, f);
  for (const p of [...S.index.files.keys()].sort()) if (isNote(p) && !hidden(p) && !opts.has(subFolderOf(p))) opts.set(subFolderOf(p), stripMdPath(p) + " (페이지 하위)");
  for (const p of list) { const own = isFolderPath(p) ? p : subFolderOf(p); if (own) for (const k of [...opts.keys()]) if (k === own || k.startsWith(own + "/")) opts.delete(k); }
  const sel = h("select", { class: "input", "aria-label": "옮길 곳" }, ...[...opts].map(([v, label]) => h("option", { value: v, text: label })));
  const body = h("label", { class: "field" }, h("span", { text: `${list.length}개를 옮길 곳` }), sel);
  const r = await dialog({ title: "옮기기", body, buttons: [{ label: "취소", value: null }, { label: "옮기기", kind: "primary", enter: true, value: () => sel.value }] });
  if (r === null || r === undefined) return;
  await movePaths(list, r);
}
const stripMdPath = (p) => (isNote(p) ? p.slice(0, -3) : p);

/** 여러 개 옮기기(링크 고치기는 movePath 규칙 그대로) — 한 번에 되돌리기 */
async function movePaths(paths, folder, { place = true } = {}) {
  const { moves, skipped } = planMove(paths, folder, { isFolder: isFolderPath });
  const orderBefore = cloneOrder(S.order);
  if (!moves.length) {
    if (skipped.some((s) => s.why === "self")) toast("자기 자신이나 자기 하위로는 옮길 수 없어요.", "warn");
    return [];
  }
  try {
    if (folder && !(await S.vault.exists(folder))) await S.vault.mkdir(folder);
  } catch (e) { toast("폴더를 만들지 못했어요: " + e.message, "err"); return []; }
  if (folder) S.ws.open[folder] = true;
  const done = [];
  let fixed = 0;
  for (const m of moves) {
    const r = await movePath(m.from, m.to, { quiet: true, record: false });
    if (r) { done.push(m); fixed += r.fixed; }
  }
  if (done.length) {
    if (place) await placeInFolder(folder, done.map((d) => basename(d.to))); // 직접 순서: 옮겨 간 폴더 맨 끝에
    TS.undo = pushUndo(TS.undo, { kind: "move", pairs: done, order: orderBefore });
    const tos = done.map((d) => d.to);
    setTreeSel({ sel: new Set(tos), anchor: tos[0], focus: tos[0] });
    renderFiles();
    toast(`${done.length}개를 옮겼어요${fixed ? ` · 링크 ${fixed}곳 고침` : ""}. 되돌리려면 Ctrl+Z.`, "ok");
  }
  return done;
}

/** 파일·폴더 하나 그대로 베끼기(폴더는 안의 것 모두) */
async function copyTree(from, to) {
  if (S.index.files.has(from)) { await S.vault.write(to, await S.vault.read(from)); return; }
  await S.vault.mkdir(to);
  for (const f of S.index.folders || []) if (f.startsWith(from + "/")) await S.vault.mkdir(to + f.slice(from.length));
  for (const p of [...S.index.files.keys()]) if (p.startsWith(from + "/")) await S.vault.write(to + p.slice(from.length), await S.vault.read(p));
}
/** 짝 [{from, to}] 대로 베끼기(이름이 겹치면 ' 1' 붙임), 페이지는 하위 폴더도 같이 */
async function copyPairs(pairs, { besideOriginal = false } = {}) {
  await flushAll();
  const created = [];
  const made = []; // [{from, dest}] — 직접 순서 자리 잡기
  const orderBefore = cloneOrder(S.order);
  try {
    for (const m of pairs) {
      const dir = dirname(m.to);
      if (dir && !(await S.vault.exists(dir))) await S.vault.mkdir(dir);
      const dest = await uniquePath(S.vault, m.to);
      await copyTree(m.from, dest);
      created.push(dest);
      made.push({ from: m.from, dest });
      const sub = isNote(m.from) && (S.index.folders || []).includes(subFolderOf(m.from)) ? subFolderOf(m.from) : null;
      if (sub && !(await S.vault.exists(subFolderOf(dest)))) { await copyTree(sub, subFolderOf(dest)); created.push(subFolderOf(dest)); }
    }
  } catch (e) { toast("복사하지 못했어요: " + e.message, "err"); }
  if (created.length) TS.undo = pushUndo(TS.undo, { kind: "copy", created, order: orderBefore });
  await refreshFiles();
  // 직접 순서: 복제는 원본 바로 아래, 다른 폴더로 복사는 그 폴더 맨 끝
  if (isManual() && made.length) {
    if (besideOriginal) for (const m of made) await placeNew(m.dest, m.from);
    else for (const dir of new Set(made.map((m) => dirname(m.dest)))) await placeInFolder(dir, made.filter((m) => dirname(m.dest) === dir).map((m) => basename(m.dest)));
    renderFiles();
  }
  const tops = created.filter((p) => S.index.files.has(p) || !created.some((q) => q !== p && isNote(q) && subFolderOf(q) === p));
  setTreeSel({ sel: new Set(tops), anchor: tops[0] ?? null, focus: tops[0] ?? null });
  if (tops.length) toast(`${tops.length}개를 복사했어요. 되돌리려면 Ctrl+Z.`, "ok");
  return created;
}
async function copyPaths(paths, folder) {
  const { moves, skipped } = planMove(paths, folder, { isFolder: isFolderPath, copy: true });
  if (!moves.length) { if (skipped.length) toast("자기 자신이나 자기 하위로는 복사할 수 없어요.", "warn"); return []; }
  if (folder) S.ws.open[folder] = true;
  return copyPairs(moves);
}
/** 밖(Windows 탐색기 등)에서 끌어 온 파일을 그 폴더로 베끼기 — 겹치면 ' 1', Ctrl+Z 는 복사 되돌리기와 같다 */
async function importDropped(files, folder) {
  const orderBefore = cloneOrder(S.order);
  let created = [];
  try { created = await importFiles(S.vault, files, folder); } catch (e) { toast("넣지 못했어요: " + e.message, "err"); }
  if (!created.length) return;
  TS.undo = pushUndo(TS.undo, { kind: "copy", created, order: orderBefore });
  if (folder) S.ws.open[folder] = true;
  await refreshFiles();
  if (isManual()) { await placeInFolder(folder, created.map(basename)); renderFiles(); }
  setTreeSel({ sel: new Set(created), anchor: created[0], focus: created[0] });
  toast(`${created.length}개를 넣었어요. 되돌리려면 Ctrl+Z.`, "ok");
}
/** 복제: 같은 폴더에 ' 1' 붙여 하나 더 */
function duplicatePaths(paths) {
  return copyPairs(topLevel(paths, isFolderPath).map((p) => ({ from: p, to: p })), { besideOriginal: true });
}

/** Ctrl+Z: 마지막 옮기기·이름 바꾸기·휴지통·복사 되돌리기 */
async function treeUndo() {
  const op = TS.undo[TS.undo.length - 1];
  if (!op) { toast("되돌릴 일이 없어요.", "info"); return; }
  TS.undo = TS.undo.slice(0, -1);
  try {
    if (op.kind === "move" || op.kind === "rename") {
      let n = 0;
      for (const m of undoPairs(op)) if (await movePath(m.from, m.to, { quiet: true, record: false })) n++;
      const back = op.pairs.map((p) => p.from).filter(treeHas);
      setTreeSel({ sel: new Set(back), anchor: back[0] ?? null, focus: back[0] ?? null });
      toast(`${op.kind === "rename" ? "이름 바꾸기" : "옮기기"}를 되돌렸어요(${n}개).`, "ok");
    } else if (op.kind === "trash") {
      let n = 0;
      for (const m of undoPairs(op)) {
        if (await S.vault.exists(m.to)) continue; // 그 자리에 새 것이 생겼으면 휴지통에 둔다
        const dir = dirname(m.to);
        if (dir && !(await S.vault.exists(dir))) await S.vault.mkdir(dir);
        await S.vault.rename(m.from, m.to);
        n++;
      }
      const backHidden = (op.hidden || []).filter((p) => undoPairs(op).some((m) => p === m.to || p.startsWith(m.to + "/")));
      if (backHidden.length) { S.settings.hiddenPages = setHiddenPages(S.settings.hiddenPages, backHidden, true); await saveSettings(); }
      await refreshFiles();
      const back = op.pairs.map((p) => p.from).filter(treeHas);
      setTreeSel({ sel: new Set(back), anchor: back[0] ?? null, focus: back[0] ?? null });
      toast(`휴지통에서 ${n}개를 되살렸어요.`, "ok");
    } else if (op.kind === "copy") {
      for (const p of [...op.created].reverse()) if (await S.vault.exists(p)) await S.vault.trash(p);
      await refreshFiles();
      toast("복사를 되돌렸어요(만든 것은 휴지통으로).", "ok");
    } else if (op.kind === "order") toast("순서를 되돌렸어요.", "ok");
    // 직접 순서도 그 일 전으로(옮기기·이름 바꾸기·휴지통·복사·순서 바꾸기 모두)
    if (op.order) { S.order = cloneOrder(op.order); await saveOrder(); renderFiles(); applyTreeSel(true); }
  } catch (e) { toast("되돌리지 못했어요: " + e.message, "err"); }
}

/** 지금 연 파일의 폴더를 펴고 탐색기에서 보이게 */
function revealActive() {
  const p = S.view && S.view.path;
  if (isSpecial(p)) return;
  let acc = "";
  for (const part of dirname(p).split("/").filter(Boolean)) { acc = acc ? acc + "/" + part : part; S.ws.open[acc] = true; }
  S._reveal = true;
  if (S.ws.side !== "files") showSide("files"); else renderFiles();
  saveWorkspace();
}

// ---------- 책갈피(.odyssey/app.json — 볼트와 같이 동기화) ----------
function isBookmarked(p) { return (S.settings.bookmarks || []).includes(p); }
async function toggleBookmark(p) {
  if (isSpecial(p)) return;
  S.settings.bookmarks = toggleFavorite(S.settings.bookmarks, p);
  await saveSettings();
  toast(S.settings.bookmarks.includes(p) ? "책갈피에 넣었어요." : "책갈피에서 뺐어요.", "ok");
  if (S.ws.side === "bookmarks") renderBookmarks();
}
/** [[링크]] 글 복사 */
function copyLink(p) { return copyText("[[" + S.index.resolver.linkText(p) + "]]", "링크를 복사했어요."); }
/** 탐색기에서 이 파일 보이기(폴더를 펴고 그 줄을 고름) */
function revealPath(p) {
  let acc = "";
  for (const part of dirname(p).split("/").filter(Boolean)) { acc = acc ? acc + "/" + part : part; S.ws.open[acc] = true; }
  saveWorkspace();
  if (S.ws.side !== "files") showSide("files"); else renderFiles();
  setTreeSel({ sel: new Set([p]), anchor: p, focus: p }, true);
  sideEl.querySelector(`.tree-item[data-path="${CSS.escape(p)}"]`)?.scrollIntoView({ block: "center" });
}
/** 파일 하나 우클릭 메뉴(홈 카드·즐겨찾기 줄·캔버스 노트 카드) — 사용자 2026-10-25 노션처럼 */
function pathMenu(p, x, y, o = {}) {
  const cov = o.cover && isNote(p) && S.index.files.has(p) ? coverInfoOf(p) : null;
  const extra = o.cover && isNote(p) && S.index.files.has(p) ? ["-", { label: "표지 색…", icon: "image", run: () => coverPalette(p, x, y) },
    ...(cov ? [{ label: "표지 없애기", icon: "x", run: () => setCoverColor(p, null) }] : [])] : [];
  const items = fileMenuItems({ exists: S.index.files.has(p), bookmarked: isBookmarked(p), special: isSpecial(p) }, {
    open: () => openFile(p),
    openTab: () => openFile(p, { newTab: true }),
    openBeside: () => openBeside([p]),
    bookmark: () => toggleBookmark(p),
    rename: () => renamePrompt(p),
    duplicate: () => duplicatePaths([p]),
    copyLink: isNote(p) ? () => copyLink(p) : null,
    copyPath: () => copyText(p, "경로를 복사했어요."),
    reveal: () => revealPath(p),
    trash: () => trashPaths([p]),
  });
  // 표지 항목은 '휴지통으로' 앞에
  const at = items.findIndex((it) => it && it.danger);
  if (extra.length) { if (at > 0) items.splice(at - 1, 0, ...extra); else items.push(...extra); }
  contextMenu(x, y, items);
}
// 즐겨찾기 = 책갈피 목록(app.json bookmarks, 동기화) · 최근 = workspace.json recent(이 기기만) — 2차 B
// ---------- 목록에서 숨기기(사용자 2026-10-25) — 계산은 pages/hide.js, 저장은 app.json hiddenPages(동기화) ----------
const userHidden = (p) => isHiddenPage(S.settings.hiddenPages, p);
const hiddenLive = () => liveHidden(S.settings.hiddenPages, treeHas);
/** 그래프 입력 — 숨긴 페이지는 빼고(그래프 칸 '숨긴 페이지' 칩을 켜면 보임). keep = 지역 그래프의 지금 노트(숨겼어도 가운데는 남김) */
function graphInputFor(gs, keep = null) {
  const input = S.index.graphInput();
  return gs && gs.showHidden ? input : graphWithoutHidden(input, S.settings.hiddenPages, keep);
}
// 그래프 기본값(설정 창 '그래프' 갈래)·보기 묶음은 볼트 설정(app.json), 전체·지역 그래프 지금 설정은 배치(workspace.json)에 따로
const graphShared = { defaults: () => S.settings.graphDefaults, presets: () => S.settings.graphPresets || {}, savePresets: (p) => { S.settings.graphPresets = p; saveSettings(); } };
/** 숨김이 바뀌면 그래프를 바로 다시 */
function refreshGraphs() {
  if (S.view && S.view.graph) S.view.graph.refresh();
  if (rightGraph) rightGraph.refresh();
}
async function hidePages(paths, on) {
  S.settings.hiddenPages = setHiddenPages(S.settings.hiddenPages, paths, on);
  await saveSettings();
  renderSide();
  refreshGraphs();
  if (S.view && S.view.kind === "home") showTab(S.ws.active, true); // 홈 목록도 바로
  if (on) toast(`${paths.length > 1 ? paths.length + "개를" : "'" + (isNote(paths[0]) ? noteName(paths[0]) : basename(paths[0])) + "'을"} 목록에서 숨겼어요. 파일·링크는 그대로예요 — 목록 아래 '숨긴 항목'에서 다시 볼 수 있어요.`, "info");
}
/** 숨긴 페이지만 따로 보기: 열기·숨기기 풀기 */
function renderHiddenPages() {
  const list = hiddenLive();
  const body = h("div", { class: "pane-body hidden-pages" });
  if (!list.length) body.append(h("div", { class: "side-empty", text: "숨긴 페이지가 없어요. 페이지 목록에서 우클릭 → '목록에서 숨기기'로 숨길 수 있어요." }));
  for (const p of list) {
    const file = S.index.files.has(p);
    const name = file ? (isNote(p) ? noteName(p) : basename(p)) : basename(p);
    const unhide = h("button", { type: "button", class: "ib hidden-unhide", title: "숨기기 풀기", "aria-label": name + " 숨기기 풀기", on: { click: (e) => { e.stopPropagation(); hidePages([p], false); } } }, icon("eye"));
    const r = h("div", { class: "tree-item " + (file ? "file" : "folder") + (S.view && S.view.path === p ? " active" : ""), tabindex: "0", title: p, data: { path: p, kind: file ? "file" : "folder" } },
      icon(file ? fileIcon(p) : "folder"), h("span", { class: "name", text: name }), h("span", { class: "hidden-where small muted", text: dirname(p) }), unhide);
    const open = () => { if (file) openFile(p); };
    r.addEventListener("click", open);
    r.addEventListener("keydown", (e) => { if (e.key === "Enter") open(); });
    r.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      contextMenu(e.clientX, e.clientY, [
        ...(file ? [{ label: "열기", icon: "file", run: () => openFile(p) }, { label: "새 탭에서 열기", icon: "plus", run: () => openFile(p, { newTab: true }) }, "-"] : []),
        { label: "숨기기 풀기", icon: "eye", run: () => hidePages([p], false) },
        { label: "경로 복사", icon: "copy", run: () => copyText(p, "경로를 복사했어요.") },
      ]);
    });
    body.append(r);
  }
  sideEl.replaceChildren(toolRow(
    iconBtn("back", "페이지 목록으로", () => showSide("files")),
    h("span", { class: "tool-label", text: `숨긴 페이지 ${list.length}개` }),
    ...(list.length ? [h("span", { class: "grow" }), iconBtn("eye", "모두 숨기기 풀기", () => hidePages(list, false))] : [])), body);
}

function renderBookmarks() {
  const list = (S.settings.bookmarks || []).filter((p) => S.index.files.has(p));
  const recent = (S.ws.recent || []).filter((p) => S.index.files.has(p));
  const body = h("div", { class: "pane-body" });
  const row = (p, fav) => {
    const r = h("div", { class: "tree-item file" + (S.view && S.view.path === p ? " active" : ""), tabindex: "0", title: p, data: { path: p, list: fav ? "favorites" : "recent" } },
      icon(fileIcon(p)), h("span", { class: "name", text: isNote(p) ? noteName(p) : basename(p) }));
    r.addEventListener("click", () => openFile(p));
    r.addEventListener("keydown", (e) => { if (e.key === "Enter") openFile(p); });
    r.addEventListener("contextmenu", (e) => { e.preventDefault(); pathMenu(p, e.clientX, e.clientY); });
    return r;
  };
  body.append(h("div", { class: "side-section-title", text: "즐겨찾기 (기기끼리 같이)" }));
  if (!list.length) body.append(h("div", { class: "side-empty", text: "즐겨찾기가 없어요. 노트 ⋮ 메뉴나 탐색기 우클릭에서 '책갈피에 넣기'를 눌러 보세요." }));
  for (const p of list) body.append(row(p, true));
  body.append(h("div", { class: "side-section-title", text: "최근 (이 기기)" }));
  if (!recent.length) body.append(h("div", { class: "side-empty", text: "최근에 연 노트가 없어요." }));
  for (const p of recent) body.append(row(p, false));
  sideEl.replaceChildren(toolRow(h("span", { class: "tool-label", text: `책갈피(즐겨찾기) ${list.length}개 · 최근 ${recent.length}개` })), body);
}

/** 폴더를 안 정하고 만든 것의 자리 — 지금 보는 노트의 폴더가 아니라 늘 설정의 '새 노트를 만들 폴더'(비우면 볼트 맨 위) [사용자 2026-12-17] */
const targetFolder = (folder) => folder ?? (S.settings.newNoteFolder || "");

// 이름 고르기~쓰기를 볼트별로 차례로 — 같은 이름 동시 생성이 같은 빈 경로를 받아 앞 글을 덮지 않게, 이름을 검사한 볼트에만 쓰게
function createIn(vault, want, text) {
  return inCreateQueue(vault, async () => { const path = await uniquePath(vault, want); await vault.writeText(path, text); return path; });
}
async function newNote(folder, name = "제목 없음", text = "", { after = null } = {}) {
  const dir = targetFolder(folder), vault = S.vault;
  // 직접 순서: 지금 페이지(또는 우클릭한 줄)와 같은 폴더면 바로 아래, 아니면 맨 끝
  const below = after || (folder === undefined && S.view && !isSpecial(S.view.path) ? S.view.path : null);
  const path = await createIn(vault, (dir ? dir + "/" : "") + name + ".md", text);
  if (vault !== S.vault) return path; // 그 사이 볼트를 바꿨으면 지금 볼트 색인·탭은 건드리지 않는다
  S.index.addFile({ path, kind: "file", mtime: Date.now(), size: text.length });
  S.index.setNote(path, text);
  await placeNew(path, below);
  await refreshFiles();
  await openFile(path, { focusTitle: name === "제목 없음" });
  return path;
}
/** 하위 페이지: '가.md' 의 하위는 '가/' 폴더 안 새 노트(SPEC 3차 1) */
async function newSubpage(parentPath) {
  const sub = subFolderOf(parentPath);
  if (!sub) return newNote();
  if (!(await S.vault.exists(sub))) await S.vault.mkdir(sub);
  S.ws.open[sub] = true;
  saveWorkspace();
  return newNote(sub);
}
function openHome() {
  let i = S.ws.tabs.findIndex((t) => t.path === HOME_TAB);
  if (i < 0) {
    const cur = S.ws.tabs[S.ws.active];
    if (cur && cur.path === NEW_TAB) { cur.path = HOME_TAB; i = S.ws.active; }
    else { S.ws.tabs.push({ path: HOME_TAB }); i = S.ws.tabs.length - 1; }
  }
  showTab(i, true);
  if (isNarrow()) closeDrawers();
}
// ---------- 꾸미는 홈(사용자 2026-10-25 '홈을 노트처럼 편집') ----------
async function homeNoteExists() {
  if (S.docs.has(HOME_PATH)) return true;
  try { return !!(await S.vault.exists(HOME_PATH)); } catch { return false; }
}
/** 홈 노트 화면: 꾸미기면 편집기(/ 메뉴에 홈 블록), 다 됨이면 읽기 화면 */
async function homeNoteView(host, t) {
  const d = await loadDoc(HOME_PATH);
  const editing = !!S.homeEdit;
  S.view.notePath = HOME_PATH;
  const scroll = h("div", { class: "doc-scroll" });
  const page = h("div", { class: "page home-page" + (editing ? " is-editing" : "") });
  S.view.scrollEl = scroll;
  host.classList.add("home-view", "home-note-view");
  host.append(navBar(t, { title: "홈", home: editing ? "edit" : "note" }), scroll);
  scroll.append(page);
  const body = h("div", { class: "editor-wrap" });
  page.append(body);
  if (!editing) { renderPreview(body, HOME_PATH); return; }
  S.view.editor = createEditor(body, {
    doc: d.text,
    onChange: (text) => onDocChange(HOME_PATH, text),
    suggest: (q) => S.index.suggest(q, 30).map((s) => ({ label: s.alias || s.name, detail: s.alias ? s.name : dirname(s.path), apply: S.index.resolver.linkText(s.path) + (s.alias ? "|" + s.alias : "") })),
    onFollow: (target) => openLink(target, HOME_PATH),
    onFollowErgo: window.__ergo ? followErgoText : undefined, // 단독판(껍데기 없음)은 평소 글처럼
    onSave: () => flushAll(),
    livePreview: true,
    rawEdit: rawEditOn(),
    editing: true,
    homeBlocks: true, // / 메뉴 맨 위에 홈 블록(다른 노트에선 맨 뒤)
    saveImage: imageSaver(""), // 홈에 붙인 그림은 볼트 맨 위 규칙으로(.odyssey 안에 숨지 않게)
  });
  page.append(h("div", { class: "page-tail", "aria-hidden": "true", on: { mousedown: (e) => { if (S.view && S.view.editor) { e.preventDefault(); const v = S.view.editor.view; v.focus(); v.dispatch({ selection: { anchor: v.state.doc.length } }); } } } }));
}
/** 홈 꾸미기 켜고 끄기 — 처음 켤 때만 홈 노트를 기본 모양으로 만든다 */
async function setHomeEdit(on) {
  if (on && !(await homeNoteExists())) {
    try {
      if (!(await S.vault.exists(".odyssey"))) await S.vault.mkdir(".odyssey");
      await S.vault.writeText(HOME_PATH, DEFAULT_HOME);
      const st = await S.vault.stat(HOME_PATH);
      if (st) S.index.addFile({ path: HOME_PATH, kind: "file", mtime: st.mtime, size: st.size });
      scheduleAutoSync();
    } catch (e) { toast("홈 노트를 만들지 못했어요: " + e.message, "err"); return; }
  }
  if (!on) await flushAll();
  S.homeEdit = !!on;
  const i = S.ws.tabs.findIndex((x) => x.path === HOME_TAB);
  if (i >= 0) await showTab(i, true);
  if (on && S.view && S.view.editor) S.view.editor.view.focus();
}
/** 기본 홈으로 되돌리기: 홈 노트를 휴지통(.trash)으로 — 되살리면 다시 쓰인다 */
async function resetHome() {
  if (!(await homeNoteExists())) return;
  const ok = await confirmPlain("기본 홈으로 되돌릴까요?", "꾸민 홈 노트(.odyssey/home.md)는 휴지통으로 옮겨요. 휴지통에서 되살릴 수 있어요.", "되돌리기");
  if (!ok) return;
  await flushAll();
  try {
    S.docs.delete(HOME_PATH);
    await S.vault.trash(HOME_PATH);
    S.index.removeFile(HOME_PATH);
    scheduleAutoSync();
  } catch (e) { toast("되돌리지 못했어요: " + e.message, "err"); return; }
  S.homeEdit = false;
  await refreshFiles();
  const i = S.ws.tabs.findIndex((x) => x.path === HOME_TAB);
  if (i >= 0) await showTab(i, true);
  toast("기본 홈으로 되돌렸어요.", "ok");
}
/** 머리말 cover → {color} | {image: 볼트 그림 경로} | null */
function coverInfoOf(path) {
  if (!isNote(path)) return null;
  const text = S.docs.get(path)?.text ?? S.index.notes.get(path)?.text ?? "";
  if (!text) return null;
  const v = parseFrontmatter(text).data.cover;
  const color = coverColorOf(v);
  if (color) return { color };
  const img = coverOf(text, path);
  return img && IMG_EXT.has(extname(img)) ? { image: img } : null;
}
const cardCoverUrls = new Map(); // 표지 그림 경로 → blob:(홈 카드) — 지금 볼트 것만(볼트를 바꾸면 forgetCovers)
function cardCoverUrl(p) {
  if (cardCoverUrls.has(p)) return cardCoverUrls.get(p);
  const vault = S.vault;
  const pr = vault.read(p).then((bytes) => S.vault !== vault ? null : URL.createObjectURL(new Blob([bytes], { type: extname(p) === "svg" ? "image/svg+xml" : "image/" + extname(p) })), () => { cardCoverUrls.delete(p); return null; });
  cardCoverUrls.set(p, pr);
  return pr;
}
/** 볼트를 바꿀 때 표지 캐시(홈 카드·갤러리)를 비우고 blob: 주소를 놓는다 — 같은 경로라도 다른 볼트 그림이다 */
function forgetCovers() {
  for (const pr of cardCoverUrls.values()) pr.then((u) => u && URL.revokeObjectURL(u));
  for (const u of coverUrls.values()) if (u) URL.revokeObjectURL(u);
  cardCoverUrls.clear(); coverUrls.clear();
}
/** 표지 색 정하기(색을 고를 때만 노트 머리말이 바뀐다). 홈이 열려 있으면 다시 그림 */
async function setCoverColor(path, color) {
  await setFrontmatterKey(path, "cover", color || null);
  if (S.view && S.view.kind === "home") { const i = S.ws.tabs.findIndex((x) => x.path === HOME_TAB); if (i >= 0) await showTab(i, true); }
}
function coverPalette(path, x, y) {
  const cur = coverInfoOf(path);
  openCoverPalette(x, y, { current: cur && cur.color ? cur.color : (cur && cur.image ? "image" : null), onPick: (c) => setCoverColor(path, c), onImage: () => pickCoverImage(path) });
}

/** 오늘 날짜 페이지(YYYY-MM-DD, @멘션 날짜와 같은 이름) 열기 — 없으면 새 노트 폴더에 만든다 */
async function openToday() {
  const name = todayName();
  const hit = S.index.resolve(name, "");
  if (hit) return openFile(hit);
  const dir = S.settings.newNoteFolder || "";
  if (dir && !(await S.vault.exists(dir))) await S.vault.mkdir(dir);
  return newNote(dir, name);
}
async function newFolder(folder) {
  const dir = folder !== undefined ? folder : "";
  const name = await askText("새 폴더", "폴더 이름", "새 폴더", { okLabel: "만들기" });
  if (!name || !name.trim()) return;
  try {
    const p = normPath((dir ? dir + "/" : "") + name.trim());
    if (await S.vault.exists(p)) { toast("이미 있는 이름이에요.", "warn"); return; }
    await S.vault.mkdir(p);
    if (dir) S.ws.open[dir] = true;
    await refreshFiles();
    if (isManual()) { await placeNew(p); renderFiles(); } // 직접 순서: 맨 끝
  } catch (e) { toast("폴더를 만들지 못했어요: " + e.message, "err"); }
}
async function newCanvas(folder) {
  const dir = targetFolder(folder), vault = S.vault;
  const path = await createIn(vault, (dir ? dir + "/" : "") + "제목 없는 캔버스.canvas", JSON.stringify({ nodes: [], edges: [] }, null, "\t"));
  if (vault !== S.vault) return path; // 그 사이 볼트를 바꿨으면 지금 볼트 목록·탭은 건드리지 않는다
  await refreshFiles();
  if (isManual()) { await placeNew(path, folder === undefined && S.view && !isSpecial(S.view.path) ? S.view.path : null); renderFiles(); }
  openFile(path);
}

async function renamePrompt(path) {
  const isFile = S.index.files.has(path);
  const cur = isFile && isNote(path) ? noteName(path) : basename(path);
  const name = await askText("이름 바꾸기", "새 이름", cur, { okLabel: "바꾸기" });
  if (!name || !name.trim() || name.trim() === cur) return;
  if (/[\\/:*?"<>|#^[\]]/.test(name)) { toast("이름에 \\ / : * ? \" < > | # ^ [ ] 는 쓸 수 없어요.", "warn"); return; }
  const target = (dirname(path) ? dirname(path) + "/" : "") + name.trim() + (isFile && isNote(path) ? ".md" : "");
  await movePath(path, target);
}

/** 이름 바꾸기·옮기기 + 그 파일을 가리키는 링크 고치기 */
/** quiet: 알림 없이(여러 개 옮기기가 한 번에 알린다) · record: 나무 되돌리기(Ctrl+Z)에 쌓기. 돌려줌 {fixed} 또는 null(못 함) */
async function movePath(from, to, { quiet = false, record = true } = {}) {
  try {
    if (!(await flushBeforeLeave())) return null;
    if (await S.vault.exists(MOVE_JOB)) { toast("이전 이동을 먼저 복구해 주세요. 볼트를 다시 열면 재시도해요.", "err"); return null; }
    to = normPath(to);
    if (await S.vault.exists(to)) { toast(`그 자리에 같은 이름이 이미 있어요: ${basename(to)}`, "warn"); return null; }
    const orderBefore = cloneOrder(S.order);
    const oldPaths = [...S.index.files.keys()];
    const renames = new Map();
    if (S.index.files.has(from)) renames.set(from, to);
    else for (const p of oldPaths) if (p.startsWith(from + "/")) renames.set(p, to + p.slice(from.length));
    // 3차 A: 페이지('가.md')를 옮기면 하위 폴더('가/')도 같이
    const subFrom = S.index.files.has(from) && isNote(from) && isNote(to) && (S.index.folders || []).includes(subFolderOf(from)) ? subFolderOf(from) : null;
    const subTo = subFrom && !(await S.vault.exists(subFolderOf(to))) ? subFolderOf(to) : null;
    if (subTo) for (const p of oldPaths) if (p.startsWith(subFrom + "/")) renames.set(p, subTo + p.slice(subFrom.length));
    const linking = new Set(S.index.notesLinkingTo([...renames.keys()]));
    for (const p of renames.keys()) if (isNote(p)) linking.add(p);
    const texts = new Map();
    for (const p of linking) texts.set(p, S.docs.get(p)?.text ?? S.index.notes.get(p)?.text ?? await S.vault.readText(p));
    const job = { from, to, subFrom, subTo, renames: [...renames], linking: [...linking] };
    // 끊겨도(전원·강제 종료) 다음에 볼트를 열 때 마저 하게 할 일을 먼저 적고, 디스크 쪽이 다 끝나면 지운다
    await S.vault.writeText(MOVE_JOB, JSON.stringify(job));
    const fixed = await finishMove(job, oldPaths, texts);
    if (subTo && S.ws.open[subFrom]) { S.ws.open[subTo] = true; delete S.ws.open[subFrom]; }
    // 열린 탭·문서 경로 고치기
    const re = (p) => renames.get(p) || p;
    for (const t of S.ws.tabs) { t.path = re(t.path); if (t.back) t.back = t.back.map(re); if (t.fwd) t.fwd = t.fwd.map(re); }
    for (const [a, b] of renames) { HTML_SCRIPTS.move(a, b); if (S.ws.wide[a]) { S.ws.wide[b] = true; delete S.ws.wide[a]; } }
    if (S.ws.recent) S.ws.recent = remapPaths(S.ws.recent, re);
    for (const [a, b] of renames) if (S.docs.has(a)) { S.docs.set(b, S.docs.get(a)); S.docs.delete(a); }
    // 옮기는 사이 새로 친 본문(dirty)은 덮지 않고 저장 안 됨으로 둔다 — 시작 때 다 저장했으므로 dirty 면 그 뒤 입력
    let kept = 0;
    for (const p of S.docs.keys()) if (texts.has(p) || [...renames.values()].includes(p)) { try { const t = await S.vault.readText(p); const d = S.docs.get(p); if (d.dirty) kept++; else d.text = t; d.saved = t; d.dirty = d.text !== t; } catch { /* 없음 */ } }
    if (kept) toast(`이름을 바꾸는 사이 고친 노트 ${kept}개는 그대로 두었어요. 저장하면 링크 고침을 덮을 수 있으니 확인해 주세요.`, "warn");
    await refreshFiles();
    await S.vault.remove(MOVE_JOB);
    renderTabs();
    if (S.view && S.view.path) { S.view.renamed = true; showTab(S.ws.active, true); }
    if (!quiet) toast(fixed ? `이름을 바꾸고 링크 ${fixed}곳을 고쳤어요.` : "이름을 바꿨어요.", "ok");
    if (record) TS.undo = pushUndo(TS.undo, { kind: dirname(from) === dirname(to) ? "rename" : "move", pairs: [{ from, to }], order: orderBefore });
    saveWorkspace();
    return { fixed };
  } catch (e) { toast("이름을 바꾸지 못했어요: " + e.message, "err"); return null; }
}

const MOVE_JOB = ".odyssey/local/move-job.json"; // 끊긴 옮기기를 다음에 마저 하는 기록(이 기기만, 동기화 안 함)

/** 옮기기의 디스크 쪽 — 파일·하위 폴더 옮기기, 직접 순서, 링크 고치기, 책갈피·숨긴 페이지.
 *  이미 한 단계는 그냥 지나가므로(옮긴 파일·고친 링크는 다시 안 건드림) 끊긴 뒤 같은 job 으로 다시 불러도 된다.
 *  texts(옛 경로 → 본문)가 없으면 옮긴 뒤 자리에서 읽는다. 돌려줌: 고친 링크 수 */
async function finishMove(job, oldPaths, texts) {
  const { from, to, subFrom, subTo } = job;
  const renames = new Map(job.renames);
  const move = async (a, b) => {
    if (await S.vault.exists(a)) {
      await S.vault.rename(a, b); // 양쪽이 있으면 충돌로 실패해야 한다
    } else if (!(await S.vault.exists(b))) throw new Error("이동할 파일이 없어요: " + a);
  };
  await move(from, to);
  if (subTo) await move(subFrom, subTo);
  // 직접 순서: 같은 폴더 이름 바꾸기는 그 자리 그대로, 다른 폴더로 옮기면 옛 목록에서 빼기(폴더 열쇠도 새 경로로)
  const nextOrder = remapOrder(S.order, from, to);
  if (orderText(nextOrder) !== orderText(S.order)) {
    const before = S.order; S.order = nextOrder;
    try { await saveOrder(); } catch (e) { S.order = before; throw e; }
  }
  const newPaths = oldPaths.map((p) => renames.get(p) || p);
  let fixed = 0, notUtf8 = 0;
  // UTF-8 아닌 노트는 다시 쓰면 바이트가 깨진다 — 링크를 고치지 않고 그대로 둔다(대체 문자가 있을 때만 원본 바이트를 확인)
  const notUtf8Note = async (p, text) => text.includes(String.fromCharCode(0xFFFD)) && decodeText(await S.vault.read(p)).bad;
  if (!job.linkEdits) {
    const edits = [];
    for (const p of job.linking) {
      const np = renames.get(p) || p;
      const text = texts ? texts.get(p) : await S.vault.readText(np);
      if (text == null) throw new Error("링크를 고칠 본문을 읽지 못했어요: " + np);
      if (await notUtf8Note(np, text)) { notUtf8++; continue; }
      const r = rewriteLinks(text, p, oldPaths, renames, newPaths, np);
      if (r.count) edits.push({ path: np, before: text, after: r.text, count: r.count });
    }
    // 상대 링크를 두 번 변환하지 않게 수정 전후를 먼저 남긴다. 중단 뒤 바깥 편집도 덮지 않는다.
    job.linkEdits = edits;
    await S.vault.writeText(MOVE_JOB, JSON.stringify(job));
  }
  for (const edit of job.linkEdits) {
    // 열린 문서의 저장과 겹치지 않게 그 경로 줄 안에서 읽고 대조한 뒤 쓴다
    fixed += await S.v.run(edit.path, async () => {
      const current = await S.vault.readText(edit.path);
      if (current === edit.after) return 0;
      if (current !== edit.before) throw new Error("이동 중 링크 본문이 바뀌었어요: " + edit.path);
      if (await notUtf8Note(edit.path, current)) { notUtf8++; return 0; } // 옛 판이 기록한 끊긴 작업도 같은 검사
      await S.vault.writeText(edit.path, edit.after);
      return edit.count;
    });
  }
  const re = (p) => renames.get(p) || p;
  let settingsDirty = false;
  const settingsBefore = { ...S.settings };
  if ((S.settings.bookmarks || []).some((p) => renames.has(p))) { S.settings.bookmarks = remapPaths(S.settings.bookmarks, re); settingsDirty = true; }
  // 숨긴 페이지도 새 경로로(사용자 2026-10-25) — 폴더면 그 안까지, 페이지면 따라 옮긴 하위 폴더까지
  const hidNext = remapHidden(S.settings.hiddenPages, [{ from, to }, ...(subTo ? [{ from: subFrom, to: subTo }] : [])]);
  if (hidNext.join("\n") !== (S.settings.hiddenPages || []).join("\n")) { S.settings.hiddenPages = hidNext; settingsDirty = true; }
  if (settingsDirty) {
    try { await saveSettings(); } catch (e) { S.settings = settingsBefore; throw e; }
  }
  if (notUtf8) toast(`UTF-8 이 아닌 노트 ${notUtf8}개는 링크를 고치지 않고 그대로 두었어요.`, "warn", 8000);
  return fixed;
}

/** 볼트를 열 때: 지난번에 끊긴 옮기기가 있으면 마저 한다(설정·순서를 읽은 뒤, 탭을 고르기 전) */
async function resumeMove() {
  let job;
  try { job = JSON.parse(await S.vault.readText(MOVE_JOB)); } catch { return; } // 없거나 반쯤 쓰임(그땐 아직 아무것도 안 옮김)
  try {
    if (!job || !job.from || !job.to || !Array.isArray(job.renames) || !Array.isArray(job.linking)) throw new Error("기록이 이상해요");
    const back = new Map(job.renames.map(([a, b]) => [b, a]));
    // 끊긴 이동 뒤에는 양쪽에 파일이 남을 수 있다. 기록의 모든 원경로를 포함한다.
    const oldPaths = [...new Set([...S.index.files.keys()].map((p) => back.get(p) || p).concat(job.renames.map(([a]) => a)))];
    const fixed = await finishMove(job, oldPaths, null);
    await refreshFiles();
    await S.vault.remove(MOVE_JOB);
    toast(`지난번에 끊긴 이름 바꾸기를 마저 했어요: ${basename(job.from)} → ${basename(job.to)}` + (fixed ? ` (링크 ${fixed}곳)` : ""), "ok");
  } catch (e) { toast("끊긴 이름 바꾸기를 마저 하지 못했어요: " + e.message, "err"); }
}

async function trashPath(path) { return trashPaths([path]); }
/** 휴지통(.trash)으로 — 여러 개는 한 번 묻는다(위험 동작이라 Enter 기본값 없음). 나무 Ctrl+Z 로 되살린다 */
async function trashPaths(paths) {
  const vault = S.vault; // 시작한 볼트에서만 옮긴다 — 기다리는 사이 볼트를 바꾸면 남은 것은 멈추고 새 볼트 탭·설정은 안 건드림
  const list = topLevel(paths.filter((p) => p && !isSpecial(p)), isFolderPath);
  if (!list.length) return;
  const what = list.length === 1 ? `'${basename(list[0])}' 을(를)` : `고른 ${list.length}개를`;
  const ok = await confirmDanger("휴지통으로 옮기기", `${what} 볼트의 .trash 폴더로 옮길까요? 바로 Ctrl+Z 를 누르거나 나중에 거기서 되살릴 수 있어요.`, "휴지통으로");
  if (!ok) return;
  if (!(await flushBeforeLeave()) || vault !== S.vault) return; // 미저장 본문을 먼저 저장 — 디스크의 옛 판만 휴지통으로 가고 편집본이 사라지지 않게
  const pairs = [];
  const goneSet = [];
  const orderBefore = cloneOrder(S.order);
  try {
    for (const path of list) {
      // 3차 A: 페이지를 지우면 하위 페이지 폴더도 같이 휴지통으로
      const sub = isNote(path) && (S.index.folders || []).includes(subFolderOf(path)) ? subFolderOf(path) : null;
      // 그 경로 줄 안에서 대조한 뒤 옮긴다 — 저장 뒤에 더 친 편집이 있으면 옮기지 않고(문서를 지우면 입력을 잃는다), 옮긴 문서는 같은 자리에서 닫아 늦은 저장이 파일을 되살리지 않게
      const to = await S.v.run(path, async () => {
        if (vault !== S.vault) return null;
        if (S.docs.get(path)?.dirty) return false;
        const t = await vault.trash(path);
        const late = S.docs.get(path); // 옮기기를 기다리는 사이 친 입력은 문서와 함께 버리지 않고 사본으로 남긴다
        const kept = late?.dirty ? await S.v.copy(path, late.text, late.bom).catch(() => null) : undefined;
        S.docs.delete(path); HTML_SCRIPTS.forget(path);
        if (kept !== undefined) toast(kept ? `'${basename(path)}' 을(를) 옮기는 사이 친 글은 '${basename(kept)}' 에 남겼어요.` : `'${basename(path)}' 을(를) 옮기는 사이 친 글을 사본으로 남기지 못했어요.`, "warn", 12000);
        return t;
      });
      if (to === null) break;
      if (to === false) { toast(`'${basename(path)}' 에 저장하지 않은 편집이 있어 휴지통으로 옮기지 않았어요.`, "warn", 8000); continue; }
      pairs.push({ from: path, to });
      goneSet.push(path);
      if (sub) { const d = await vault.trash(sub).catch(() => null); if (d) { pairs.push({ from: sub, to: d }); goneSet.push(sub); } }
      if (vault !== S.vault) break;
    }
  } catch (e) { toast("옮기지 못했어요: " + e.message, "err"); }
  if (!pairs.length) return;
  if (vault !== S.vault) { toast("볼트가 바뀌어 남은 휴지통 옮기기를 멈췄어요(옮긴 것은 그 볼트 .trash 에 있어요).", "info"); return; }
  // 숨긴 페이지: 휴지통으로 간 것은 목록에서 빼고, Ctrl+Z 로 되살리면 다시 넣는다(사용자 2026-10-25)
  const hid = dropHidden(S.settings.hiddenPages, goneSet);
  TS.undo = pushUndo(TS.undo, { kind: "trash", pairs, order: orderBefore, hidden: hid.dropped });
  // 직접 순서: 지운 것은 목록에서 빼기(Ctrl+Z 면 위 orderBefore 로 돌아감)
  let nextOrder = S.order;
  for (const g of goneSet) nextOrder = dropFromOrder(nextOrder, g);
  if (orderText(nextOrder) !== orderText(S.order)) { S.order = nextOrder; await saveOrder(); }
  const gone = (p) => goneSet.some((g) => p === g || p.startsWith(g + "/"));
  S.ws.tabs = S.ws.tabs.filter((t) => !gone(t.path));
  if (!S.ws.tabs.length) S.ws.tabs = [{ path: NEW_TAB }];
  S.ws.active = Math.max(0, Math.min(S.ws.active, S.ws.tabs.length - 1));
  let settingsDirty = false;
  if ((S.settings.bookmarks || []).some(gone)) { S.settings.bookmarks = remapPaths(S.settings.bookmarks, (p) => (gone(p) ? null : p)); settingsDirty = true; }
  if (hid.dropped.length) { S.settings.hiddenPages = hid.list; settingsDirty = true; }
  if (settingsDirty) await saveSettings();
  if (S.ws.recent) S.ws.recent = remapPaths(S.ws.recent, (p) => (gone(p) ? null : p));
  await refreshFiles();
  renderTabs();
  showTab(S.ws.active, true);
  toast(list.length > 1 ? `${list.length}개를 휴지통(.trash)으로 옮겼어요. 되돌리려면 Ctrl+Z.` : "휴지통(.trash)으로 옮겼어요.", "ok");
}

// ---------- 찾기 ----------
function renderSearch(focus) {
  focus ||= !!sideEl.querySelector(".search-input:focus");
  const input = h("input", { class: "input search-input", type: "search", placeholder: "낱말 · \"구절\" · tag:#이름 · path:폴더 · -빼기", value: S.searchQuery, "aria-label": "찾기" });
  const out = h("div", { class: "list" });
  let seq = 0; // 늦게 온 뜻 찾기 답이 새 질문 화면을 덮지 않게
  const textRow = (r, q) => {
    const item = h("button", { type: "button", class: "list-item", data: { path: r.path }, on: { click: () => openFile(r.path, { line: r.matches[0]?.line, find: q }) } },
      h("div", { class: "title" }, noteName(r.path), r.total ? h("span", { class: "count", text: String(r.total) }) : null),
      dirname(r.path) ? h("div", { class: "snip path", text: dirname(r.path) }) : null);
    for (const m of r.matches.slice(0, 3)) {
      const snip = h("div", { class: "snip" });
      const s = Math.max(0, m.start - 30);
      const mk = parseMarks(m.text); // 줄 끝 앱 속성({.pink})은 찾은 자리가 그 앞이면 보이지 않게(사용자 2026-10-25)
      const tailEnd = mk && m.end <= mk.from ? Math.min(mk.from, m.end + 60) : m.end + 60;
      snip.append(m.text.slice(s, m.start), h("mark", { text: m.text.slice(m.start, m.end) }), m.text.slice(m.end, tailEnd));
      snip.addEventListener("click", (e) => { e.stopPropagation(); openFile(r.path, { line: m.line, find: q }); }); // 누른 일치 줄을 가운데로(R0745)
      item.append(snip);
    }
    return item;
  };
  // 뜻 찾기(R0747): 글자 결과를 먼저 그리고, 답이 오면 글자 줄에 '글자'·'글자·뜻' 표시를 달고 뜻만 맞은 노트를 '뜻' 줄로 덧붙인다. 못 쓰면(단독판·모델 없음) 아무 표시 없이 글자 결과만
  const addSense = async (q, res, mine) => {
    const got = await senseNotes(q);
    if (!got || mine !== seq) return;
    const hits = Object.assign(got.filter((x) => S.index.files.has(x.path)), { partial: got.partial }); // 지금 볼트에 있는 파일만(색인이 낡은 경우, Ctrl+P 와 같다 — R0747 결함 10)
    const { textKinds, extra } = mergeNoteHits(res.map((r) => r.path), hits);
    for (const el of out.querySelectorAll(".list-item[data-path]")) {
      const k = textKinds.get(el.dataset.path);
      if (k) el.querySelector(".title").firstChild.after(h("span", { class: "kind-badge", text: k })); // 이름 바로 뒤, 일치 수는 오른쪽 끝 그대로
    }
    for (const x of extra) {
      const item = h("button", { type: "button", class: "list-item sense-row", data: { path: x.path }, on: { click: () => openFile(x.path, { line: x.line, center: true }) } }, // 뜻 일치: 칠 없이 그 문단을 가운데로
        h("div", { class: "title" }, noteName(x.path), h("span", { class: "kind-badge sense", text: "뜻" })),
        dirname(x.path) ? h("div", { class: "snip path", text: dirname(x.path) }) : null,
        x.snippet ? h("div", { class: "snip", text: x.snippet }) : null);
      out.append(item);
    }
    if (hits.partial) out.append(h("div", { class: "sense-note", role: "status", text: "뜻 색인 중 — 뜻 줄은 일부만 보여요" }));
  };
  const run = (withSense = true) => {
    S.searchQuery = input.value;
    const mine = ++seq;
    out.replaceChildren();
    const q = input.value.trim();
    if (!q) { out.append(h("div", { class: "empty", text: "찾을 말을 넣어 주세요. 예: 회의 tag:#일 path:2026" })); return; }
    const res = S.index.search(q);
    out.append(h("div", { class: "result-count", text: `${res.length}개 노트` }));
    for (const r of res) out.append(textRow(r, q));
    if (withSense) addSense(q, res, mine);
  };
  let composing = false;
  input.addEventListener("compositionstart", () => { composing = true; });
  input.addEventListener("compositionend", () => { composing = false; run(); });
  // 글자 결과는 기준처럼 150ms 쉬고 조합 중에도 갱신한다. 한글 조합 중에 멈추는 것은 모델 질의(뜻 줄)뿐이다(R0747 결함 4)
  input.addEventListener("input", debounce(() => run(!composing), 150));
  sideEl.replaceChildren(h("div", { class: "search-box" }, icon("search"), input), h("div", { class: "pane-body" }, out));
  run();
  if (focus) setTimeout(() => input.focus(), 0);
}

function searchFor(q) { S.searchQuery = q; showSide("search"); }

// ---------- 탭 ----------
function tabLabel(t) {
  if (t.path === GRAPH_TAB) return "그래프";
  if (t.path === NEW_TAB) return "새 탭";
  if (t.path === HOME_TAB) return "홈";
  if (t.path.startsWith(DB_TAB)) return basename(t.path.slice(DB_TAB.length)) || "볼트 DB"; // 3차 C 폴더 DB
  return isNote(t.path) ? (isUntitledName(noteName(t.path)) ? "제목 없음" : noteName(t.path)) : basename(t.path);
}
function tabIcon(t) {
  if (t.path === GRAPH_TAB) return "graph";
  if (t.path === NEW_TAB) return "plus";
  if (t.path === HOME_TAB) return "eye";
  if (t.path.startsWith(DB_TAB)) return "base";
  return fileIcon(t.path); // 형식별(fileview.js)
}

/** 탭 줄 그리기 — 칸마다 탭 줄·끌어 옮기기·그룹·우클릭은 web/js/panes/panes.js */
function renderTabs() { renderPaneTabs(); }
/** 탭 우클릭 메뉴 끝에 붙는 앱 항목(책갈피·탐색기) */
function tabMenuExtra(t) {
  return isSpecial(t.path) ? [] : [{ label: isBookmarked(t.path) ? "책갈피에서 빼기" : "책갈피에 넣기", icon: "bookmark", run: () => toggleBookmark(t.path) }, { label: "탐색기에서 보이기", icon: "locate", run: () => { showTab(S.ws.tabs.indexOf(t)).then(revealActive); } },
    ...(isNote(t.path) ? [{ label: "링크 복사", icon: "link", run: () => copyLink(t.path) }] : []), { label: "경로 복사", icon: "copy", run: () => copyText(t.path, "경로를 복사했어요.") }];
}

function newTab() {
  S.ws.tabs.push({ path: NEW_TAB });
  showTab(S.ws.tabs.length - 1, true);
}
async function closeOtherTabs() {
  if (!(await flushBeforeLeave())) return false;
  const keep = S.ws.tabs[S.ws.active];
  const drop = othersToClose(S.ws.tabs, keep, sameP); // 나눈 화면에서는 같은 칸 안만, 고정 탭은 빼고(사용자 2026-10-25)
  S.ws.tabs = S.ws.tabs.filter((t) => !drop.includes(t));
  for (const t of drop) if (!S.ws.tabs.some((x) => x.path === t.path)) S.docs.delete(t.path);
  if (!S.ws.tabs.length) S.ws.tabs = [{ path: NEW_TAB }];
  S.ws.active = Math.max(0, S.ws.tabs.indexOf(keep));
  showTab(S.ws.active, true);
}

async function openFile(path, { line, heading, block, find, center = false, newTab: inNew = false, focusTitle = false } = {}) {
  if (await openPadFile(window, S.vault, path, toast)) return; // ErgoDesigner 탭 안: 볼트 패드 폴더의 .odpad 는 패드 탭에서 연다(R0746 가7)
  let i = S.ws.tabs.findIndex((t) => t.path === path && inFocusedPane(t)); // 나눈 화면: 초점 칸 안에서 찾는다
  if (i < 0) {
    HTML_SCRIPTS.release(path); // 복원으로 열렸던 .html 도 사용자가 직접 다시 열면 켠 채로
    const tab = { path, mode: "source", back: [], fwd: [] }; // 3차 A: 늘 한 화면(실시간 미리보기)
    const cur = S.ws.tabs[S.ws.active];
    if (inNew || !cur) { S.ws.tabs.push(tab); i = S.ws.tabs.length - 1; }
    else {
      // 지금 탭에서 열기 — 뒤로 가기 기록을 남긴다
      await flushAll();
      if (cur.path !== NEW_TAB) tab.back = [...(cur.back || []), cur.path].slice(-50);
      else tab.back = cur.back || [];
      if (cur.pane) tab.pane = cur.pane; if (cur.group) tab.group = cur.group; // 나눈 칸·탭 그룹 자리 그대로
      S.ws.tabs[S.ws.active] = tab; i = S.ws.active;
    }
  }
  await showTab(i, true);
  // find(검색어, R0745): 낱말이 나온 자리를 칠하고 첫 일치를 가운데로 굴린다. 칠할 자리가 없으면(tag:·path: 만 쓴 검색 등) 원래 가야 할 자리로 간다.
  const marked = find ? markFindIn(find, line, heading) : 0;
  // center(R0747): 뜻 찾기 줄로 왔다 — 칠 없이 그 줄(문단)을 가운데로
  if (!marked && (line !== undefined || heading || block)) jumpTo({ line, heading, block, center });
  if (focusTitle) setTimeout(() => { const t = viewHost.querySelector(".doc-title"); if (t) { t.focus(); t.select(); } }, 30);
  if (isNarrow()) closeDrawers();
}

/** 지금 보는 노트(편집기 또는 읽기 화면)에 검색어의 낱말 자리를 칠하고 누른 일치를 가운데로. 칠한 수(편집기가 없거나 낱말이 없으면 0) */
function markFindIn(query, line, heading) {
  const v = S.view;
  if (!v || (!v.editor && !v.previewEl)) return 0;
  const { terms } = parseQuery(String(query));
  if (line === undefined && heading) { // 제목으로 온 링크는 그 제목 줄에 가까운 일치부터
    const want = slugify(heading), hit = (S.index.notes.get(v.path)?.parsed.headings || []).find((x) => slugify(x.text) === want);
    if (hit) line = hit.line;
  }
  if (v.stopScroll) v.stopScroll(); // 지난 스크롤 자리로 되돌리기를 멈춘다(jumpTo 와 같다)
  if (v.editor) return v.editor.markFind(terms, line ?? null);
  return markPreview(v.previewEl, terms, { line: line ?? null, scroller: v.scrollEl || null }); // 읽기 화면
}

/** 뒤로(-1)·앞으로(+1) — 지운 파일은 건너뛴다 */
async function goHistory(dir) {
  const t = S.ws.tabs[S.ws.active];
  if (!t) return false;
  // 도식 고치기 창·필기 칸이 열려 있으면 노트를 바꾸지 않는다 — 바꾸면 편집기가 부서지고 창의 저장이 죽은 뷰로 가 고친 도식이 사라진다(R0748 결함 찾기 1회차; 뒤로 가기·Alt+←·단추·팔레트 모두 여기를 지난다)
  if (diagramOverlayOpen() || inkOpen()) return false;
  const from = dir < 0 ? (t.back ||= []) : (t.fwd ||= []);
  const to = dir < 0 ? (t.fwd ||= []) : (t.back ||= []);
  while (from.length) {
    const p = from.pop();
    // 색인에 없어도 볼트에 있으면 간다 — 막 만든 노트가 겹친 목록 다시 읽기 사이 잠깐 색인에서 빠져 앞으로 기록을 버리던 것(화면 시험 Alt+→ 흔들림)
    if (!isSpecial(p) && !S.index.files.has(p) && !(await S.vault.stat(p).catch(() => null))) continue;
    if (!(await flushBeforeLeave())) { from.push(p); return false; }
    if (!isSpecial(t.path)) to.push(t.path);
    if (!S.ws.tabs.some((x) => x !== t && x.path === t.path)) S.docs.delete(t.path); // 다른 칸이 같은 노트를 열고 있으면 캐시를 둔다(closeTab 과 같게)
    HTML_SCRIPTS.release(p);
    t.path = p; delete t.scroll; // 다른 노트로 갔으니 옛 노트의 스크롤 자리는 버린다
    if (!t.mode) t.mode = "source";
    await showTab(S.ws.active, true);
    return true;
  }
  return false;
}

function openGraphTab() {
  let i = S.ws.tabs.findIndex((t) => t.path === GRAPH_TAB);
  if (i < 0) {
    const cur = S.ws.tabs[S.ws.active];
    if (cur && cur.path === NEW_TAB) { cur.path = GRAPH_TAB; i = S.ws.active; }
    else { S.ws.tabs.push({ path: GRAPH_TAB }); i = S.ws.tabs.length - 1; }
  }
  showTab(i, true);
  if (isNarrow()) closeDrawers();
}

function openGraphNode(id) {
  if (id.startsWith("#")) { searchFor("tag:" + id); return; }
  if (id.startsWith("?")) { const p = S.view && !isSpecial(S.view.path) ? S.view.path : ""; openLink(id.slice(1), p); return; }
  openFile(id, { newTab: true });
}

/** 탭 닫기 — 고정 탭은 닫지 않고 알림만(사용자 2026-10-25, 모든 닫기 길이 여기로 온다). 닫았으면 true */
async function closeTab(i) {
  const t = S.ws.tabs[i];
  if (!canCloseTab(t)) { toast(PINNED_CLOSE_MSG, "info", 3000); return false; }
  if (!(await flushBeforeLeave())) return false;
  S.ws.tabs.splice(i, 1);
  if (t && !S.ws.tabs.some((x) => x.path === t.path)) { S.docs.delete(t.path); HTML_SCRIPTS.release(t.path); }
  if (!S.ws.tabs.length) { S.ws.tabs = [{ path: NEW_TAB }]; S.ws.active = 0; }
  else S.ws.active = paneAfterClose(t, i); // 같은 칸의 이웃 탭, 칸이 비면 칸을 닫고 이웃 칸으로
  renderTabs();
  showTab(S.ws.active, true);
  saveWorkspace();
  return true;
}

function destroyView() {
  const v = S.view;
  if (!v) return;
  if (v.editor) v.editor.destroy();
  if (v.graph) v.graph.destroy();
  if (v.canvas) v.canvas.destroy();
  if (v.db) v.db.destroy(); // 3차 C 폴더 DB
  if (v.blobUrl) URL.revokeObjectURL(v.blobUrl);
  if (v.coverUrl) URL.revokeObjectURL(v.coverUrl);
  if (v.file) v.file.destroy(); // 파일 보기(그림·PDF·재생기·표)
  closeErgoCard(window); // 링크 카드는 그 노트 화면의 것 — 화면이 바뀌면 닫는다(R0726 2단계)
  S.view = null;
}

const BAD_TEXT_MSG = "UTF-8 글이 아니라(예: CP949 노트·엑셀 csv) 고치면 깨질 수 있어 읽기만 해요. 기본 앱으로 여세요.";
async function loadDoc(path) {
  if (S.docs.has(path)) return S.docs.get(path);
  const vault = S.vault;
  // UTF-8 이 아니면 bad(읽기만, 노트·캔버스도), 앞 BOM 은 저장 때 되살림(엑셀 csv)
  const { text, bom, bad } = decodeText(await vault.read(path));
  // 읽는 사이 볼트가 바뀌었거나 다른 읽기가 먼저 넣었으면 옛 결과는 버리고 지금 것을 쓴다(새 볼트 캐시에 옛 본문 안 넣게)
  if (S.vault !== vault || S.docs.has(path)) return loadDoc(path);
  const d = { text, saved: text, dirty: false, bom, bad };
  S.docs.set(path, d);
  return d;
}

/** 탭 보이기 — 그 탭이 있는 칸으로 초점을 옮겨 차례대로 그린다(panes.js) */
function showTab(i, force = false) { return paneShow(i, force); }
async function showTabNow(i, force = false) {
  if (i < 0 || i >= S.ws.tabs.length) return;
  if (!force && i === S.ws.active && S.view) return;
  if (S.view && S.view.path) await flushAll();
  // 이름만 바뀌어 다시 그린다: 제목을 치고 본문으로 온 커서를 새 편집기로 넘긴다. 한글 조합 중이면 그 글자가 끝난 뒤에(편집기를 바꾸면 조합이 깨진다)
  const was = S.view?.renamed ? S.view.editor : null;
  for (let n = 0; was?.view.composing && n < 60; n++) await new Promise((r) => setTimeout(r, 50));
  const caret = was?.view.hasFocus ? { sel: was.view.state.selection.main, editing: was.editing } : null;
  S.ws.active = i;
  const t = S.ws.tabs[i];
  const old = [...viewHost.children]; // 새 화면이 다 차기 전까지 옛 화면을 그대로 둔다(빈 프레임 없이 한 번에 바뀜) — 전이는 넣지 않는다
  destroyView();
  renderTabs();
  saveWorkspace();
  const host = h("div", { class: "view view-loading" }); // 투명으로 두고 채움(초점·크기 재기는 그대로 됨), 다 차면 보이고 옛 화면을 걷는다
  for (const o of old) o.inert = true;
  viewHost.append(host);
  try {
    if (t.path === NEW_TAB) {
      S.view = { kind: "new", path: NEW_TAB };
      host.replaceWith(newTabView(t));
    } else if (t.path === HOME_TAB) {
      // 꾸미는 홈(사용자 2026-10-25): 홈 노트(.odyssey/home.md)가 있으면 그 노트, 없으면 기본 홈. 열기만으로는 파일을 만들지 않는다
      S.view = { kind: "home", path: HOME_TAB };
      if (!(await homeNoteExists())) { S.homeEdit = false; host.replaceWith(renderHome(navBar(t, { title: "홈", home: "default" }))); }
      else await homeNoteView(host, t);
    } else if (t.path.startsWith(DB_TAB)) {
      // 3차 C: 폴더 = DB 전체 페이지(설정은 '<폴더>/_db.json')
      const folder = t.path.slice(DB_TAB.length);
      S.view = { kind: "db", path: t.path, folder };
      const fill = h("div", { class: "doc-scroll odb-page-scroll" });
      host.append(navBar(t, { title: basename(folder) || "볼트 DB" }), fill);
      S.view.db = mountFolderDbPage(fill, folder);
    } else if (t.path === GRAPH_TAB) {
      S.view = { kind: "graph", path: GRAPH_TAB };
      const fill = h("div", { class: "view-fill" });
      host.append(navBar(t, { title: "그래프" }), fill);
      S.view.graph = new GraphView(fill, { input: (gs) => graphInputFor(gs), center: () => null, onOpen: (id) => openGraphNode(id), settings: S.ws.graph, saveSettings: (s) => { S.ws.graph = s; saveWorkspace(); }, ...graphShared });
    } else if (isCanvas(t.path)) {
      const d = await loadDoc(t.path);
      S.view = { kind: "canvas", path: t.path };
      const fill = h("div", { class: "view-fill" });
      host.append(navBar(t, {}), fill);
      if (d.bad) fill.append(h("p", { class: "badge warn", text: BAD_TEXT_MSG }), h("pre", { class: "fv-raw", text: d.text }));
      else S.view.canvas = new CanvasView(fill, {
        text: d.text,
        onChange: (text) => onDocChange(t.path, text),
        readNote: async (p) => { const r = S.index.resolve(p, t.path) || p; try { return S.docs.get(r)?.text ?? await S.vault.readText(r); } catch { return null; } },
        render: (text, p) => renderMarkdown(text, { resolve: (x) => (x ? S.index.resolve(x, p || t.path) : p) }).html,
        onOpenFile: (p) => openFile(S.index.resolve(p, t.path) || p, { newTab: true }),
        onOpenHere: (p) => openFile(S.index.resolve(p, t.path) || p),
        pickFile: () => pickNote("카드로 넣을 노트"),
      });
    } else if (!isNote(t.path) && (await fileTabView(t, host)) !== "text") {
      // fileTabView 가 그렸다(그림·PDF·소리·영상·csv 표·모르는 형식). "text" 면 아래 편집기로(글·코드·csv 원문)
    } else {
      const d = await loadDoc(t.path);
      S.view = { kind: "note", path: t.path };
      S.ws.recent = pushRecent(S.ws.recent, t.path);
      const md = isNote(t.path);
      const scroll = h("div", { class: "doc-scroll" });
      const page = h("div", { class: md ? pageClassName(parseFrontmatter(d.text).data, !!S.ws.wide[t.path]) + (t.mode === "raw" ? " raw" : "") : "page" + (S.ws.wide[t.path] ? " wide" : "") }); // 3차 A: 머리말 font·small·full
      S.view.scrollEl = scroll;
      host.append(navBar(t, { md }), scroll);
      if (md) {
        const cover = coverOf(d.text, t.path);
        const cc = coverColorOf(parseFrontmatter(d.text).data.cover);
        if (cover) scroll.append(coverBlock(t.path, cover));
        else if (cc) scroll.append(colorCoverBlock(t.path, cc)); // 표지 색(사용자 2026-10-25)
      }
      scroll.append(page);
      S.view.stopScroll = keepScroll(scroll, t, saveWorkspace); // 지난번 스크롤 자리로 되돌리고 바뀌는 대로 기록(R0714)
      page.append(pageHead(t, d.text, md));
      const body = h("div", { class: "editor-wrap" });
      const propsUi = md && t.mode !== "raw" && !d.bad ? mountNoteProps(page, { path: t.path, text: d.text, latest: () => S.docs.get(t.path)?.text, editor: () => (S.view && S.view.path === t.path && S.view.editor ? S.view.editor.view : null), apply: (next) => { onDocChange(t.path, next); if (t.mode === "preview" && S.view && S.view.path === t.path && S.view.previewEl) renderPreview(S.view.previewEl, t.path); } }) : null; // 노트 속성 칸
      page.append(body, h("div", { class: "page-tail", "aria-hidden": "true", on: { mousedown: (e) => { if (S.view && S.view.editor) { e.preventDefault(); const v = S.view.editor.view; v.focus(); v.dispatch({ selection: { anchor: v.state.doc.length } }); } } } }));
      if (t.mode === "preview" && md) renderPreview(body, t.path);
      else if (d.bad) body.append(h("p", { class: "badge warn", text: BAD_TEXT_MSG }), h("pre", { class: "fv-raw", text: d.text }));
      else {
        S.view.editor = createEditor(body, {
          doc: d.text,
          onChange: (text) => { onDocChange(t.path, text); updateTemplatePicker(page, text); if (propsUi) propsUi.update(text); },
          suggest: (q) => S.index.suggest(q, 30).map((s) => ({ label: s.alias || s.name, detail: s.alias ? s.name : dirname(s.path), apply: S.index.resolver.linkText(s.path) + (s.alias ? "|" + s.alias : "") })),
          onFollow: (target) => openLink(target, t.path),
          onFollowErgo: window.__ergo ? followErgoText : undefined, // 단독판(껍데기 없음)은 평소 글처럼
          onSave: () => flushAll(),
          livePreview: t.mode === "raw" || !md ? false : S.settings.livePreview !== false, // 3차 A: 원문 보기(⋮·Ctrl+E)만 끔. 글·코드 파일은 늘 원문
          rawEdit: rawEditOn(),
          editing: !md || !d.text.trim(), // 사용자 2026-10-24: 열면 읽기(빈 새 노트만 바로 편집), 더블클릭으로 편집. 글·코드 파일은 바로 편집(읽기·편집 칩이 없음)
          onEditing: syncEditChip,
          saveImage: imageSaver(t.path),
        });
        syncEditChip(S.view.editor.editing);
        if (caret) {
          const ed = S.view.editor, end = ed.view.state.doc.length;
          if (caret.editing) ed.setEditing(true);
          ed.view.dispatch({ selection: { anchor: Math.min(caret.sel.anchor, end), head: Math.min(caret.sel.head, end) } });
          ed.focus();
        }
      }
      if (md) {
        // 3차 A: 페이지 안 하위 페이지 · 빈 새 페이지의 틀 목록
        const tail = page.querySelector(".page-tail");
        if (t.mode !== "preview" && !d.bad) tail.before(templatePicker(t.path, d.text, async () => {
          await showTab(S.ws.active, true);
          const v = S.view && S.view.editor && S.view.editor.view; // 틀을 입힌 뒤 커서는 글 끝(머리말이 원문으로 펼쳐지지 않게)
          if (v) { S.view.editor.setEditing(true); v.dispatch({ selection: { anchor: v.state.doc.length } }); v.focus(); }
        }));
        const subs = subpageList(t.path);
        if (subs) tail.before(subs);
      }
    }
  } catch (e) {
    host.append(h("div", { class: "doc-scroll" }, h("div", { class: "page" }, h("p", { class: "badge err", text: "✕ 파일을 열지 못했어요: " + (e && e.message || String(e)) }))));
  }
  host.classList.remove("view-loading");
  for (const o of old) o.remove();
  renderRight();
  updateStatus();
  if (S.ws.side === "files") renderFiles();
  else if (S.ws.side === "bookmarks") renderBookmarks();
}

// ---------- 노트 아닌 파일(사용자 2026-10-25 "옵시디언처럼 pdf나 다른 파일이 보였으면" "편집도 가능한 정도") — 화면은 fileview.js ----------
/** 파일마다 이 기기 기억(PDF 마지막 쪽·재생 위치) — workspace.json, 200개 넘으면 오래된 것부터 뺌 */
const fileState = (p) => (S.ws.fileState || {})[p] || {};
function rememberFile(p, o) {
  const fs = (S.ws.fileState ||= {});
  fs[p] = { ...fs[p], ...o };
  const ks = Object.keys(fs);
  if (ks.length > 200) delete fs[ks[0]];
  saveWorkspace();
}
/** 설치형만: 기본 앱으로 열기·폴더에서 보기(Rust vault_open_path, 볼트 안·실행 파일 막음) */
const externalOpener = (p) => (S.vault && S.vault.openExternal && !phoneUi() ? // 안드로이드: 기본 앱·폴더에서 보기(xdg-open 갈래)가 실패해 단추를 안 둔다(R0688)
   async (reveal) => { try { await S.vault.openExternal(p, reveal); } catch (e) { toast("열지 못했어요: " + (e.message || e), "err"); } } : null);

/** 편집한 그림 저장 — 사본(이름 ' 편집') 또는 원본 덮어쓰기(그 사이 바뀌었으면 거절, 옛 판은 .trash 에 먼저) */
async function saveEditedImage(path, bytes, { overwrite, ext }, seen) {
  const vault = seen.vault; // 그림 보기를 연 볼트 — 기다리는 사이 볼트를 바꿔도 다른 볼트 그림을 백업·덮어쓰지 않는다
  if (overwrite) {
    const now = await vault.stat(path);
    if (seen.mtime && now && now.mtime !== seen.mtime) throw new Error("그 사이 원본이 바뀌었어요 — 사본으로 저장해 주세요.");
    await vault.mkdir(".trash");
    await vault.write(await uniquePath(vault, ".trash/" + basename(path)), await vault.read(path));
    await vault.write(path, bytes);
    seen.mtime = (await vault.stat(path))?.mtime;
    toast("원본을 바꿨어요. 옛 판은 휴지통(.trash)에 있어요.", "ok");
  } else {
    const p = await uniquePath(vault, editedName(path, ext));
    await vault.write(p, bytes);
    toast(`사본 '${basename(p)}' 을(를) 저장했어요.`, "ok");
  }
  if (vault !== S.vault) return;
  await refreshFiles();
  scheduleAutoSync();
}

/** PDF 메모 노트 쓰기 — 없으면 만들고, 있으면 평소 저장 길(writeNote: 열린 편집기·스냅샷·동기화) */
async function writeMemoNote(p, text) {
  if (S.index.files.has(p)) { await writeNote(p, text); return; }
  await S.vault.writeText(p, text);
  await refreshFiles();
  S.index.setNote(p, text);
  scheduleAutoSync();
}

/** 노트 아닌 파일 탭 그리기. "text" 를 돌려주면 부른 쪽이 편집기(글·코드·csv 원문)로 그린다 */
async function fileTabView(t, host) {
  const kind = t.mode === "text" ? "text" : fileKind(t.path);
  const st = (await S.vault.stat(t.path).catch(() => null)) || S.index.files.get(t.path) || null;
  const size = st ? st.size : 0;
  const ext = externalOpener(t.path);
  const show = (kindName, v) => { S.view = { kind: kindName, path: t.path, file: v }; host.append(navBar(t, {}), v.el); return null; };
  const other = (note = "") => show("other", otherView({ path: t.path, stat: st, note, openExternal: ext,
    asText: kind === "other" && size <= TEXT_MAX ? () => { t.mode = "text"; saveWorkspace(); showTab(S.ws.active, true); } : null }));
  if (kind === "text") return size > TEXT_MAX ? other(`글 파일이 ${fmtBytes(TEXT_MAX)} 보다 커서 편집기로 열지 않아요.`) : "text";
  if (kind === "csv") {
    if (size > TEXT_MAX) return other(`표 파일이 ${fmtBytes(TEXT_MAX)} 보다 커서 열지 않아요.`);
    const d = await loadDoc(t.path);
    if (t.mode === "raw" || d.bad) return "text";
    const v = sheetView({ path: t.path, text: d.text, onChange: (x) => onDocChange(t.path, x), toRaw: () => { t.mode = "raw"; saveWorkspace(); showTab(S.ws.active, true); } });
    show("sheet", v);
    S.view.sheet = v; // 나눈 칸·바깥 바뀜 맞추기(panes.js paneDocSync)
    return null;
  }
  if (kind === "html") {
    // 설치형: 그려진 모습이 기본, 원문은 글 편집기(R0690). 웹판·원문 전환·그려 보기를 못 여는 볼트는 글 편집기로
    if (t.mode === "raw" || !S.vault.htmlUrl) return "text";
    const vault = S.vault;
    return show("html", htmlView({ path: t.path, url: (scripts) => vault.htmlUrl(t.path, { scripts }), openExternal: ext,
      scripts: HTML_SCRIPTS.isOn(t.path), onScripts: (on) => HTML_SCRIPTS.set(t.path, on) })); // 끈 선택은 경로 기준으로 기억(보기를 새로 만들어도 유지)
  }
  if (kind === "other") return other();
  const stream = kind === "image" ? null : await streamUrl(t.path, kind, size);
  const pdfVault = kind === "pdf" && S.vault instanceof TauriVault ? S.vault : null;
  if (!stream && !pdfVault && size > BLOB_MAX) return other(`${fmtBytes(BLOB_MAX)} 보다 큰 파일은 앱 안에서 열지 않아요 — 기본 앱으로 여세요.`);
  const bytes = stream || pdfVault ? null : await S.vault.read(t.path);
  if (kind === "image") {
    const seen = { mtime: st && st.mtime, vault: S.vault };
    return show("image", imageView({ path: t.path, bytes, neighbors: imageNeighbors([...S.index.files.keys()].filter((p) => !treeHidden(p)), t.path),
      open: (p) => openFile(p), markDirty: (on) => paneMarkDirty(t.path, on), save: (b, o) => saveEditedImage(t.path, b, o, seen) }));
  }
  if (kind === "pdf") {
    const pdfPath = t.path, memo = memoPath(pdfPath);
    const page = S.pdfJump && S.pdfJump.path === t.path ? S.pdfJump.page : fileState(t.path).page || 1;
    S.pdfJump = null;
    return show("pdf", pdfView({ path: pdfPath, bytes, stream, size, readRange: pdfVault ? (begin, end) => pdfVault.readRange(pdfPath, begin, end) : null,
      page, setPage: (n) => rememberFile(pdfPath, { page: n }), openExternal: ext,
      memos: { link: S.index.resolver.linkText(pdfPath), write: (text) => writeMemoNote(memo, text),
        open: async (line) => { // 메모가 아직 없으면 머리말만 있는 메모 노트를 만들고 연다(없는 파일을 열어 '열지 못했어요' 나던 것)
          if (!S.index.files.has(memo) && !(await S.vault.exists(memo))) await writeMemoNote(memo, `# ${basename(pdfPath)} 메모\n\n`);
          openFile(memo, { newTab: true, line });
        },
        read: async () => S.docs.get(memo)?.text ?? (S.index.files.has(memo) ? await S.vault.readText(memo) : "") } }));
  }
  return show(kind, mediaView({ path: t.path, bytes, stream, kind, pos: fileState(t.path).pos || 0, savePos: (pos) => rememberFile(t.path, { pos }),
    fallback: size <= BLOB_MAX ? () => { noStream.add(t.path); showTab(S.ws.active, true); } : null }));
}

/** 설치판 큰 파일은 asset 주소(Range 로 필요한 부분만): 소리·영상은 STREAM_MIN, PDF 는 BLOB_MAX 넘을 때(작은 PDF 는 blob 그대로). 못 받으면 null → 통째로 읽음 */
const noStream = new Set(); // asset 으로 못 튼 파일 — 다시 그리면 blob 으로
async function streamUrl(p, kind, size) {
  if (!S.vault.mediaUrl || noStream.has(p) || size <= (kind === "pdf" ? BLOB_MAX : STREAM_MIN)) return null;
  return S.vault.mediaUrl(p).catch(() => null);
}

/** 노트 안 ![[파일]] 끼움(읽기 화면·실시간 미리보기 카드 공용): PDF 틀(#page=·#height=)·재생기·csv 표 앞부분. 그린 게 없으면 false */
const embedUrls = new Map(); // 경로 → {mtime, url} — 같은 파일을 여러 번 끼워도 한 번만 읽음. shortcut: 볼트를 닫을 때까지 남음, 많아지면 오래된 것 풀기
/** 볼트를 바꿀 때 끼운 첨부 캐시를 비우고 blob: 주소를 놓는다 — 같은 경로·mtime 이라도 다른 볼트 파일이다 */
function forgetEmbeds() {
  for (const e of embedUrls.values()) URL.revokeObjectURL(e.url);
  embedUrls.clear();
}
async function mountFileEmbed(el, p, sub = "") {
  const kind = fileKind(p);
  const f = S.index.files.get(p);
  if (!f || !["pdf", "audio", "video", "csv"].includes(kind)) return false;
  if (kind === "csv") {
    if (f.size > TEXT_MAX) return false;
    const { text } = decodeText(await S.vault.read(p));
    const rows = parseCsv(text, csvDelim(p, text)).slice(0, 21);
    el.replaceChildren(h("div", { class: "fv-embed-sheet" }, h("table", { class: "fv-sheet" }, ...rows.map((r, i) => h("tr", {}, ...r.map((c) => h(i ? "td" : "th", { text: c })))))));
    return true;
  }
  let e = embedUrls.get(p);
  const vault = S.vault;
  if (!e || e.mtime !== f.mtime || e.vault !== vault) {
    const stream = await streamUrl(p, kind, f.size);
    if (!stream && f.size > BLOB_MAX) return false;
    const url = stream || URL.createObjectURL(new Blob([await vault.read(p)], { type: mimeOf(p) }));
    if (S.vault !== vault) { URL.revokeObjectURL(url); return false; } // 읽는 사이 볼트가 바뀌면 옛 첨부를 캐시·화면에 쓰지 않는다
    if (e) URL.revokeObjectURL(e.url);
    e = { mtime: f.mtime, vault, url };
    embedUrls.set(p, e);
  }
  if (kind === "pdf") {
    const r = pdfRef(sub);
    const fr = h("iframe", { class: "fv-pdf fv-embed-pdf", src: e.url + (r.page ? "#page=" + r.page : ""), title: basename(p) + " PDF" });
    if (r.height) fr.style.height = Math.min(4000, r.height) + "px";
    el.replaceChildren(fr);
  } else el.replaceChildren(h(kind === "audio" ? "audio" : "video", { class: "fv-" + kind, controls: true, preload: "metadata", src: e.url }));
  return true;
}

/** 빈 새 탭: 가운데 알약 단추 넷 */
function newTabView(t) {
  const pill = (ic, label, fn, key, attrs = {}) => h("button", { type: "button", class: "pill", on: fn ? { click: fn } : undefined, ...attrs }, icon(ic), h("span", { text: label }), key ? h("span", { class: "kbd", text: key }) : null);
  return h("div", { class: "view" },
    t ? navBar(t, { title: "새 탭" }) : null,
    h("div", { class: "new-tab" },
      pill("new-note", "새 노트", () => newNote(), "Ctrl + N"),
      pill("base", "새 베이스", () => newBase(), null, { title: "지금 폴더의 노트를 표로 보는 새 노트(```odb)" }),
      pill("canvas", "새 캔버스", () => newCanvas()),
      pill("search", "파일로 이동하기", quickSwitcher, "Ctrl + O")));
}

/** 탭 아래 줄: 뒤로·앞으로 · 경로 제목 · (원문/읽기) · ⋮ */
function navBar(t, { title, md = false, home = null }) {
  const back = iconBtn("back", "뒤로 (Alt+←)", () => goHistory(-1), { disabled: t.back && t.back.length ? null : "" });
  const fwd = iconBtn("forward", "앞으로 (Alt+→)", () => goHistory(1), { disabled: t.fwd && t.fwd.length ? null : "" });
  const crumb = h("div", { class: "crumb" });
  if (title) crumb.append(h("span", { class: "cur", text: title }));
  else {
    // 3차 A: 폴더 조각에 같은 이름 페이지가 있으면 누르면 그 상위 페이지로
    for (const c of crumbParts(t.path, (p) => S.index.files.has(p))) {
      crumb.append(c.page ? h("button", { type: "button", class: "dir crumb-page", text: c.name, title: c.page, on: { click: () => openFile(c.page) } }) : h("span", { class: "dir", text: c.name }), h("span", { class: "sep", text: "/" }));
    }
    crumb.append(h("span", { class: "cur", text: tabLabel(t) }));
  }
  const acts = h("div", { class: "nav-acts" });
  // 3차 A 한 화면: 원문↔읽기 단추는 없앰. 원문 보기·잠금 중일 때만 끄는 단추, 그리고 즐겨찾기 별
  if (!md && t.mode === "raw" && fileKind(t.path) === "csv") acts.append(h("button", { type: "button", class: "ghost-btn mode-chip", title: "칸 고치기 표로", on: { click: () => { t.mode = "source"; saveWorkspace(); showTab(S.ws.active, true); } } }, icon("f-table"), "표로 보기"));
  if (!md && fileKind(t.path) === "html") { // .html: 그려진 모습 ↔ 원문(글 편집기). 그려 보기를 못 여는 곳(웹판)은 까닭만
    const raw = t.mode === "raw", seg = (label, on, tip, mode) => h("button", { type: "button", class: "ghost-btn" + (on ? " mode-chip" : ""), "aria-pressed": String(on), title: tip,
      on: { click: () => { if (on) return; t.mode = mode; saveWorkspace(); showTab(S.ws.active, true); } } }, label);
    acts.append(S.vault.htmlUrl ? h("div", { class: "html-seg", role: "group", "aria-label": "보기 방식" }, seg("보기", !raw, "그려진 모습으로 보기", "source"), seg("원문", raw, "글(코드)로 고치기", "raw"))
      : h("span", { class: "muted small", title: "그려진 모습은 설치형 앱에서만 보여요(웹판은 안전한 틀을 만들 수 없어 원문으로 열어요)", text: "원문 보기(그려 보기는 설치형만)" }));
  }
  if (md && t.mode === "raw") acts.append(h("button", { type: "button", class: "ghost-btn mode-chip", title: "원문 보기 끄기 (Ctrl+E)", on: { click: () => setMode("source") } }, icon("edit"), "원문 보기"));
  if (md && t.mode === "preview") acts.append(h("button", { type: "button", class: "ghost-btn mode-chip", title: "항상 읽기 풀기", on: { click: () => setMode("source") } }, icon("lock"), "항상 읽기"));
  else if (md) acts.append(h("button", { type: "button", class: "ghost-btn edit-chip", "data-state": "read", title: "편집으로 바꾸기 (본문 더블클릭)", on: { click: toggleEditing } }, icon("edit"), h("span", { text: "읽기" })));
  if (!isSpecial(t.path)) acts.append(iconBtn("bookmark", isBookmarked(t.path) ? "즐겨찾기에서 빼기" : "즐겨찾기에 넣기", async (e) => { const b = e.currentTarget; await toggleBookmark(t.path); b.setAttribute("aria-pressed", String(isBookmarked(t.path))); b.title = isBookmarked(t.path) ? "즐겨찾기에서 빼기" : "즐겨찾기에 넣기"; b.setAttribute("aria-label", b.title); }, { "aria-pressed": String(isBookmarked(t.path)), class: "ib fav-btn" }));
  if (!isSpecial(t.path)) acts.append(iconBtn("more-v", "더 보기", (e) => fileMenu(t, e.currentTarget)));
  if (home) {
    // 꾸미는 홈: '홈 꾸미기' ↔ '다 됨', ⋮ 에 '기본 홈으로 되돌리기'(홈 노트가 있을 때만)
    const editing = home === "edit";
    acts.append(h("button", { type: "button", class: "ghost-btn home-edit-toggle" + (editing ? " on" : ""), "aria-pressed": String(editing), title: editing ? "꾸미기 끝내기" : "홈을 노트처럼 고쳐 꾸미기", on: { click: () => setHomeEdit(!editing) } }, icon(editing ? "check" : "edit"), h("span", { text: editing ? "다 됨" : "홈 꾸미기" })));
    if (home !== "default") acts.append(iconBtn("more-v", "홈 더 보기", (e) => { const r = e.currentTarget.getBoundingClientRect(); contextMenu(r.right - 240, r.bottom + 4, [
      { label: "기본 홈으로 되돌리기", icon: "history", run: resetHome },
      { label: "홈 원문 보기", icon: "edit", run: () => openFile(HOME_PATH, { newTab: true }) },
    ]); }, { class: "ib home-more" }));
  }
  return h("div", { class: "navbar" }, back, fwd, crumb, acts);
}

function fileMenu(t, anchor) {
  const path = t.path;
  const md = isNote(path);
  const r = anchor.getBoundingClientRect();
  const fm = md ? parseFrontmatter(S.docs.get(path)?.text ?? "").data : {};
  contextMenu(r.right - 240, r.bottom + 4, [
    // 3차 A: 한 화면 — 원문 보기는 여기와 Ctrl+E 에만, 페이지 스타일(머리말 font·small·full)
    ...(md ? [{ label: "원문 보기", icon: "edit", hint: "Ctrl+E", checked: t.mode === "raw", run: () => setMode(t.mode === "raw" ? "source" : "raw") },
      { label: "항상 읽기(더블클릭해도 편집 안 됨)", icon: "lock", checked: t.mode === "preview", run: () => setMode(t.mode === "preview" ? "source" : "preview") },
      { header: "페이지 스타일" },
      ...PAGE_FONTS.map(([k, label]) => ({ label: "글꼴 " + label, icon: k === "mono" ? "command" : "rename", checked: pageStyle(fm).font === k, run: () => setPageStyle(path, "font", k) })),
      { label: "작은 글자", icon: "narrow", checked: pageStyle(fm).small, run: () => setPageStyle(path, "small", !pageStyle(fm).small) },
      { label: "전체 폭", icon: "wide", checked: pageStyle(fm, !!S.ws.wide[path]).full, run: () => setPageStyle(path, "full", !pageStyle(fm, !!S.ws.wide[path]).full) }, "-",
      { label: "하위 페이지 추가", icon: "plus", run: () => newSubpage(path) },
      { label: fm.icon ? "아이콘 바꾸기" : "아이콘 추가", icon: "smile", run: () => pickPageIcon(path) },
      { label: fm.cover ? "표지 바꾸기" : "표지 추가", icon: "image", run: () => pickCover(path) }, "-",
      ...(embedded(window) ? [{ label: "링크 복사 (ErgoDesigner 링크)", icon: "link", run: () => copyErgoLink() }] : []), // 다른 탭(패드·허브·노트)에 붙여 건너가는 `ergo://note/…` (R0726)
      { label: "블록 링크 복사", icon: "link", run: () => copyBlockLink() },
      { label: "블록 끼움 복사(동기 블록)", icon: "link", run: () => copyBlockLink(true) },
      ...EXPORT_PAPERS.map(([k, label]) => ({ label: "HTML로 내보내기 · " + label, icon: "link-out", checked: readExportPaper(localStorage) === k, run: () => exportHtmlWaiting(path, k) })),
      { label: "PDF로 인쇄", icon: "file", run: () => printNote() }, "-"] : []),
    { label: isBookmarked(path) ? "책갈피에서 빼기" : "책갈피에 넣기", icon: "bookmark", run: () => toggleBookmark(path) },
    { label: "이름 바꾸기", icon: "rename", run: () => renamePrompt(path) },
    { label: "탐색기에서 보이기", icon: "locate", run: revealActive },
    { label: "이 탭 복제", icon: "copy", run: () => { S.ws.tabs.push({ path, mode: t.mode, back: [], fwd: [] }); showTab(S.ws.tabs.length - 1, true); } },
    "-",
    { label: "백링크 보기", icon: "link", run: () => showRight("backlinks") },
    { label: "지역 그래프 보기", icon: "graph", run: () => showRight("local") },
    { label: "이 기기 스냅샷에서 복구", icon: "history", run: () => snapshotDialog(path) },
    { label: "서버 판 기록", icon: "sync", run: () => serverHistoryDialog(path) },
    "-", { label: "휴지통으로", icon: "trash", danger: true, run: () => trashPath(path) },
  ]);
}

/** 전체 폭(옛 넓게 보기) — 3차 A 부터 머리말 full 로 노트마다 저장 */
function toggleWide(path) {
  if (!isNote(path)) return;
  const fm = parseFrontmatter(S.docs.get(path)?.text ?? S.index.notes.get(path)?.text ?? "").data;
  return setPageStyle(path, "full", !pageStyle(fm, !!S.ws.wide[path]).full);
}
/** 페이지 스타일 한 키(font·small·full) — 기본값이면 머리말에서 뺀다 */
async function setPageStyle(path, key, value) {
  // 전체 폭은 사용자가 바꿀 때만 머리말에 쓰고, 그 노트의 옛 넓게 보기 값은 지운다(그 뒤로는 머리말이 기준)
  const hadLegacy = key === "full" && !!S.ws.wide[path];
  if (hadLegacy) { delete S.ws.wide[path]; saveWorkspace(); }
  await setFrontmatterKey(path, key, styleValue(key, value));
  // 머리말이 그대로여도(끄기 = 키 없음) 옛 값을 지웠으니 화면은 다시 그린다
  if (hadLegacy && S.view && S.view.path === path) await showTab(S.ws.active, true);
}

// ---------- 페이지 머리: 아이콘·표지·큰 제목 (머리말 icon:·cover:) ----------
function coverOf(text, path) {
  const v = parseFrontmatter(text).data.cover;
  if (!v || typeof v !== "string") return null;
  const raw = v.trim().replace(/^!?\[\[/, "").replace(/\]\]$/, "").split("|")[0];
  if (!raw.trim() || /^[a-z]+:/i.test(raw)) return null; // [[]] 는 현재 노트로 풀리므로 빈 값 거절, 바깥 주소는 불러오지 않는다(CSP)
  const p = S.index.resolve(raw, path) || normPath(raw);
  return S.index.files.has(p) ? p : null;
}

function coverBlock(path, coverPath) {
  const img = h("img", { alt: "" });
  const box = h("div", { class: "page-cover" }, img,
    h("div", { class: "cover-acts" },
      h("button", { type: "button", class: "ghost-btn", on: { click: (e) => pickCover(path, e) } }, "표지 바꾸기"),
      h("button", { type: "button", class: "ghost-btn", on: { click: () => setFrontmatterKey(path, "cover", null) } }, "표지 지우기")));
  S.vault.read(coverPath).then((bytes) => {
    if (!S.view || S.view.path !== path) return;
    const url = URL.createObjectURL(new Blob([bytes], { type: extname(coverPath) === "svg" ? "image/svg+xml" : "image/" + extname(coverPath) }));
    S.view.coverUrl = url;
    img.src = url;
  }).catch(() => box.remove());
  return box;
}

/** 색 표지(머리말 cover: pink 등) — 홈 카드 위 칸과 같은 색 */
function colorCoverBlock(path, color) {
  return h("div", { class: `page-cover cover-color cover-${color}`, data: { cover: color } },
    h("div", { class: "cover-acts" },
      h("button", { type: "button", class: "ghost-btn", on: { click: (e) => pickCover(path, e) } }, "표지 바꾸기"),
      h("button", { type: "button", class: "ghost-btn", on: { click: () => setFrontmatterKey(path, "cover", null) } }, "표지 지우기")));
}

function pageHead(t, text, md) {
  const fm = md ? parseFrontmatter(text).data : {};
  const head = h("div", { class: "page-head" + (fm.icon ? " has-icon" : "") });
  if (md) {
    const ctl = h("div", { class: "page-controls" });
    if (!fm.icon) ctl.append(h("button", { type: "button", class: "ghost-btn", on: { click: () => pickPageIcon(t.path) } }, icon("smile"), "아이콘 추가"));
    if (!coverOf(text, t.path) && !coverColorOf(fm.cover)) ctl.append(h("button", { type: "button", class: "ghost-btn page-add-cover", on: { click: (e) => pickCover(t.path, e) } }, icon("image"), "표지 추가"));
    head.append(ctl);
    if (fm.icon) head.append(h("button", { type: "button", class: "page-icon", title: "아이콘 바꾸기", "aria-label": "아이콘 바꾸기", text: String(fm.icon), on: { click: () => pickPageIcon(t.path) } }));
  }
  head.append(docTitle(t));
  return head;
}

/** 큰 제목 = 파일 이름(바꾸면 이름 바꾸기 + 링크 고치기) */
function docTitle(t) {
  const name = () => (isNote(t.path) ? noteName(t.path) : basename(t.path));
  // 3차 A: 아직 제목을 안 친 노트('제목 없음', '제목 없음 2')는 빈 칸 + 흐린 '제목 없음'
  const shown = () => (isNote(t.path) && isUntitledName(name()) ? "" : name());
  const title = h("input", { class: "doc-title", value: shown(), "aria-label": "노트 이름", spellcheck: "false", placeholder: "제목 없음" });
  const commit = async () => {
    const v = title.value.trim();
    const cur = name();
    if (!v || v === cur) { title.value = shown(); return; }
    if (isNote(t.path) && isUntitledName(cur)) {
      // 처음 친 제목으로 파일 이름(못 쓰는 글자는 빈칸, 같은 이름이 있으면 번호)
      const fname = titleToFileName(v);
      if (!fname) { title.value = shown(); return; }
      const dir = dirname(t.path);
      const target = await uniquePath(S.vault, (dir ? dir + "/" : "") + fname + ".md");
      await movePath(t.path, target);
      return;
    }
    if (/[\\/:*?"<>|#^[\]]/.test(v)) { toast("이름에 \\ / : * ? \" < > | # ^ [ ] 는 쓸 수 없어요.", "warn"); title.value = cur; return; }
    await movePath(t.path, (dirname(t.path) ? dirname(t.path) + "/" : "") + v + (isNote(t.path) ? ".md" : ""));
  };
  title.addEventListener("keydown", (e) => {
    if ((e.key === "Enter" || (e.key === "Tab" && !e.shiftKey && S.view?.editor)) && !isImeKeyEvent(e)) { e.preventDefault(); title.blur(); if (S.view && S.view.editor) S.view.editor.focus(); }
    if (e.key === "Escape") { title.value = shown(); title.blur(); }
  });
  title.addEventListener("blur", commit);
  return title;
}

/** 머리말 한 키 넣기·바꾸기·빼기(value=null) — 나머지 글은 그대로 */
function setFrontmatterText(text, key, value) {
  const fm = parseFrontmatter(text);
  const line = value === null ? null : `${key}: ${/^[\w가-힣./ -]+$/u.test(value) && !/^\s|\s$/.test(value) ? value : JSON.stringify(value)}`;
  const keyRe = new RegExp(`^${key}\\s*:`);
  if (!fm.present) return line === null ? text : `---\n${line}\n---\n${text}`;
  const open = /^---[ \t]*\r?\n/.exec(text)[0];
  const nl = open.endsWith("\r\n") ? "\r\n" : "\n";
  let lines = fm.raw.length ? fm.raw.split(/\r?\n/) : [];
  const at = lines.findIndex((l) => keyRe.test(l));
  if (at >= 0) {
    // 뒤따르는 들여쓴 줄(목록 값)도 같이 바꾼다
    let end = at + 1;
    while (end < lines.length && /^\s+\S/.test(lines[end])) end++;
    lines.splice(at, end - at, ...(line === null ? [] : [line]));
  } else if (line !== null) lines.push(line);
  lines = lines.filter((l, i) => l.trim() || i < lines.length - 1);
  const rest = text.slice(fm.end);
  if (!lines.length) return rest;
  return open + lines.join(nl) + nl + "---" + nl + rest;
}

async function setFrontmatterKey(path, key, value) {
  try {
    const d = await loadDoc(path);
    if (d.bad) { toast("UTF-8 이 아닌 노트라 머리말을 고칠 수 없어요.", "warn"); return; }
    const next = setFrontmatterText(d.text, key, value);
    if (next === d.text) return;
    if (S.view && S.view.path === path && S.view.editor) S.view.editor.setText(next);
    else onDocChange(path, next);
    await saveDoc(path);
    if (S.view && S.view.path === path) {
      const top = S.view.scrollEl ? S.view.scrollEl.scrollTop : 0;
      await showTab(S.ws.active, true);
      if (S.view && S.view.scrollEl) S.view.scrollEl.scrollTop = top;
    }
  } catch (e) { toast("머리말을 고치지 못했어요: " + e.message, "err"); }
}

async function pickPageIcon(path) {
  const cur = parseFrontmatter((await loadDoc(path)).text).data.icon;
  const input = h("input", { class: "input", value: cur ? String(cur) : "", placeholder: "이모지나 글자 하나", "aria-label": "아이콘 직접 넣기" });
  let finishFn = null;
  const grid = h("div", { class: "emoji-grid" }, ...PAGE_EMOJI.map((em) => h("button", { type: "button", class: "emoji", text: em, "aria-label": em, on: { click: () => finishFn && finishFn(em) } })));
  const buttons = [{ label: "취소", value: null }, { label: "넣기", kind: "primary", enter: true, value: () => input.value.trim() || null }];
  if (cur) buttons.unshift({ label: "아이콘 지우기", kind: "danger", value: "" });
  const r = await dialog({ title: "페이지 아이콘", body: h("div", {}, grid, h("label", { class: "field" }, h("span", { text: "직접 넣기" }), input)), buttons, onOpen: (_box, finish) => { finishFn = finish; } });
  if (r === null) return;
  await setFrontmatterKey(path, "icon", r === "" ? null : r);
}

/** 표지 추가·바꾸기: 색 고르기 칸(9색) + 그림 고르기 — 사용자 2026-10-25 */
function pickCover(path, e) {
  const el = e && e.currentTarget && e.currentTarget.getBoundingClientRect ? e.currentTarget : null;
  const r = el ? el.getBoundingClientRect() : { left: innerWidth / 2 - 120, bottom: innerHeight / 3 };
  coverPalette(path, r.left, r.bottom + 4);
}
async function pickCoverImage(path) {
  const imgs = [...S.index.files.keys()].filter((p) => IMG_EXT.has(extname(p)) && !p.startsWith(".trash/"));
  if (!imgs.length) { toast("볼트에 그림 파일이 없어요. 그림을 볼트 폴더에 넣은 뒤 다시 해 주세요.", "info"); return; }
  palette({
    placeholder: "표지로 쓸 그림 고르기",
    emptyText: "찾은 그림이 없어요.",
    items: (q) => imgs.map((p) => ({ label: basename(p), sub: dirname(p), path: p, icon: "image", score: q ? fuzzyScore(q, p) : 0 })).filter((x) => x.score >= 0).sort((a, b) => b.score - a.score).slice(0, 60),
    onPick: (it) => setFrontmatterKey(path, "cover", it.path),
  });
}

async function setMode(mode) {
  const t = S.ws.tabs[S.ws.active];
  if (!t || !isNote(t.path)) return;
  await flushAll();
  t.mode = mode;
  saveWorkspace();
  showTab(S.ws.active, true);
}

// ---------- 저장 ----------
// 열린 문서의 디스크 일(저장·다시 읽기·모두 저장)은 볼트 세션(docdisk.js)이 맡는다. 여기는 앱 쪽 고리와 한 줄 감싸기.
const liveIndex = debounce((path, text) => { if (path === HOME_PATH) return; S.index.setNote(path, text); renderRight(); }, 400);
/** 볼트를 열 때마다 새 세션(S.v) — 화면 쪽 고리(ui)·타이머·순수 도구를 건네 준다 */
function newSession(vault, meta) {
  return openSession({ vault, id: meta.id, docs: S.docs, index: S.index,
    ui: {
      toast, paneDocSync, paneMarkDirty, updateStatus, scheduleAutoSync, afterNoteSaved, addSnapshot, renderSide, liveIndex,
      flushLayout: () => flushWorkspace(),
      deviceName: () => S.sync?.deviceName,
      indexSaved: (path, text) => { if (path !== HOME_PATH) S.index.setNote(path, text); }, // 홈 노트는 찾기·그래프·백링크에 안 넣는다
      show: (path, text, dirty) => {
        paneDocSync(path, text, dirty); // 나눈 다른 칸에 열린 같은 노트도
        if (S.view && S.view.path === path) {
          if (S.view.editor) S.view.editor.setText(text);
          else if (S.view.canvas) S.view.canvas.setText(text);
          else if (S.view.kind === "note") showTab(S.ws.active, true);
        } else if (path === HOME_PATH && S.view && S.view.kind === "home") {
          if (S.view.editor) S.view.editor.setText(text); else showTab(S.ws.active, true);
        }
      },
      redraw: (path) => {
        if (S.ws.tabs.filter((t) => t.path === path).length > 1) paneShowAll();
        else if (S.view && S.view.path === path) showTab(S.ws.active, true);
      },
    },
    timers: { setTimeout: (f, ms) => setTimeout(f, ms), clearTimeout: (t) => clearTimeout(t) },
    lib: { mergeText, isBig, copyNamed, decodeText } });
}
function onDocChange(path, text) {
  S.v.edit(path, text);
}
/** force: 동기화 중이어도 쓴다(닫기·종료 — 받은 판은 이미 훅이 메모리에서 합쳤다) */
function saveDoc(path, force = false) {
  return S.v.save(path, { force });
}
/** 바깥(동기화·바깥 프로그램이 고친 안 쓰기 등)에서 파일이 바뀐 뒤 열린 문서에 반영. given 이 있으면 동기화 받기 훅(SyncClient.onPull) — 규칙·돌려주는 값은 docdisk.js reload */
function reloadDoc(path, given) {
  return S.v.reload(path, given);
}
/** force: 동기화 중이어도 저장(닫기·종료). 볼트가 없으면 화면 배치만 */
function flushAll({ force = false } = {}) {
  return S.v ? S.v.flush({ force }) : flushWorkspace();
}
const SYNC_WAIT_MAX = 8000; // 닫기 전 저장이 동기화 끝을 기다리는 상한(ms)
async function flushBeforeLeave() {
  if (S.v?.held) await Promise.race([S.syncing?.done, new Promise((r) => setTimeout(r, SYNC_WAIT_MAX))]); // 받은 판과 합친 뒤 저장하도록 끝을 기다린다
  while (!(await flushAll({ force: !!S.v?.held }))) {
    const retry = await dialog({ title: "아직 저장하지 못했어요", body: h("p", { text: "저장하지 못한 문서나 화면 배치가 있어요. 내용을 유지한 채 저장을 다시 시도할 수 있어요." }),
      buttons: [{ label: "닫지 않음", enter: true, value: false }, { label: "다시 시도", kind: "primary", value: true }] });
    if (retry !== true) return false;
  }
  return true;
}
// 브라우저 beforeunload에서는 비동기 완료를 기다릴 수 없다. 배치만 바뀌면 확인 창 없이 시도하고, 설치형 종료는 트레이에서 기다린다.
window.addEventListener("beforeunload", (e) => { const dirty = [...S.docs.values()].some((d) => d.dirty); if (dirty || workspacePending || workspaceWriting) flushAll({ force: true }); if (dirty) e.preventDefault(); });
// 폰: 앱이 가려지거나(visibilitychange hidden) 페이지가 내려가면(pagehide) 700ms 자동 저장을 기다리지 않고 바로 밀어 넣는다 — 안드로이드가 백그라운드 앱을 아무 때나 죽이므로. 쓸 것이 없으면 아무 일도 안 한다.
const flushOnHide = () => { if ([...S.docs.values()].some((d) => d.dirty) || workspacePending) Promise.resolve(flushAll()).catch(() => {}); };
document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") flushOnHide(); });
window.addEventListener("pagehide", flushOnHide);

// ---------- 읽기 모드 ----------
function renderPreview(container, path) {
  const d = S.docs.get(path);
  const r = renderMarkdown(d.text, { resolve: (target) => (target ? S.index.resolve(target, path) : path) });
  const inner = h("div", { class: "inner" });
  const props = Object.entries(r.frontmatter.present ? r.frontmatter.data : {}).filter(([k]) => k !== "icon" && k !== "cover");
  if (props.length) {
    // 머리말 = 속성 표(아이콘·표지는 페이지 머리에 따로 보인다)
    const fm = h("div", { class: "frontmatter" });
    for (const [k, v] of props) fm.append(h("div", { class: "prop" }, h("span", { class: "prop-key", text: k }), h("span", { class: "prop-val", text: Array.isArray(v) ? v.join(", ") : String(v ?? "") })));
    inner.append(fm);
  }
  const html = h("div", {});
  html.innerHTML = r.html; // renderMarkdown 은 정화기를 거친 HTML 만 낸다
  inner.append(html);
  const pv = h("div", { class: "preview", tabindex: "0" }, inner);
  container.replaceWith(pv);
  S.view.previewEl = pv;
  mountWidgets(pv, r, path);
  mountHomeSlots(pv, r); // 꾸미는 홈 블록(다 됨 화면)
  const hydrated = hydratePreview(pv, path, 0); // 내보내기는 끼움·그림 읽기가 끝나기를 기다린다
  enhancePreview(pv, { path, text: d.text }); // 3차 B: 목차·도식·수식·진행도·카드
  pv.addEventListener("click", (e) => {
    const a = e.target.closest("a");
    if (a && a.classList.contains("internal-link")) { e.preventDefault(); openLink(a.dataset.href, path, e.ctrlKey || e.metaKey); return; }
    if (a && a.classList.contains("tag")) { e.preventDefault(); searchFor("tag:#" + a.dataset.tag); return; }
    if (a && a.classList.contains("external-link")) { e.preventDefault(); window.open(a.href, "_blank", "noopener,noreferrer"); return; }
    if (e.target.classList.contains("copy-code")) {
      const code = e.target.parentElement.querySelector("code");
      navigator.clipboard.writeText(code ? code.textContent : "").then(() => toast("코드를 복사했어요.", "ok"), () => toast("복사하지 못했어요.", "err"));
      return;
    }
    if (e.target.classList.contains("task-box")) toggleTask(path, Number(e.target.dataset.line));
  });
  return hydrated;
}

async function hydratePreview(el, path, depth) {
  for (const img of el.querySelectorAll("img[data-vault-src]")) {
    const p = S.index.resolve(img.dataset.vaultSrc, path) || img.dataset.vaultSrc;
    try {
      const bytes = await S.vault.read(p);
      const ink = extname(p) === "svg" && sniffInk(bytes) ? inkImageUrl(bytes) : null; // 필기 칸 그림: 화면용 색 보정(어둡게)·폰에서 눌러 이어 쓰기
      if (ink) { img.classList.add("ink-embed"); img.dataset.inkPath = p; img.dataset.inkDark = ink.dark ? "1" : ""; }
      img.src = ink ? ink.url : URL.createObjectURL(new Blob([bytes], { type: extname(p) === "svg" ? "image/svg+xml" : "image/" + extname(p) }));
    } catch { img.alt = `그림을 찾지 못했어요: ${img.dataset.vaultSrc}`; }
  }
  // ![[책.pdf#page=3]]·![[노래.mp3]]·![[표.csv]] 끼움(사용자 2026-10-25): 줄 하나 카드(data-file-embed)·글 안 끼움(embed-note) 모두 파일 보기로
  for (const em of el.querySelectorAll("[data-file-embed], .embed-note[data-embed]")) {
    const [target, sub = ""] = (em.dataset.fileEmbed || em.dataset.embed).split("#");
    const p = S.index.resolve(target, path);
    if (!p || isNote(p) || isCanvas(p) || em.querySelector(":scope > .fv-embed")) continue;
    const body = h("div", { class: "fv-embed" });
    if (await mountFileEmbed(body, p, sub).catch(() => false)) em.append(body);
  }
  if (depth >= 2) return;
  for (const em of el.querySelectorAll(".embed-note[data-embed]")) {
    const [target, sub] = em.dataset.embed.split("#");
    const p = S.index.resolve(target, path);
    if (!p || !isNote(p)) continue;
    try {
      let text = S.docs.get(p)?.text ?? await S.vault.readText(p);
      if (sub && sub.startsWith("^")) {
        // 블록 끼워 보기(동기 블록): 원본 노트의 ^id 블록만 — 원본을 고치면 끼운 곳이 모두 바뀐다
        const bt = blockText(text, sub.slice(1));
        text = bt === null ? `> 블록 ^${sub.slice(1)} 을(를) '${noteName(p)}' 에서 찾지 못했어요.` : bt;
        em.classList.add("embed-block");
      } else if (sub) text = sliceHeading(text, sub);
      em.dataset.embedPath = p;
      const body = h("div", { class: "embed-body" });
      const rr = renderMarkdown(text, { resolve: (t) => (t ? S.index.resolve(t, p) : p) });
      body.innerHTML = rr.html; // 정화기를 거친 HTML
      em.querySelector(":scope > .embed-body")?.remove();
      em.append(body);
      mountWidgets(body, rr, p);
      mountHomeSlots(body, rr); // 끼운 노트 안 홈 블록
      await hydratePreview(body, p, depth + 1);
      enhancePreview(body, { path: p, text }); // 3차 B
    } catch { /* 없는 노트 */ }
  }
}

function sliceHeading(text, sub) {
  const lines = text.split("\n");
  const want = slugify(sub.replace(/^\^/, ""));
  let start = -1, level = 0;
  for (let i = 0; i < lines.length; i++) {
    const m = /^(#{1,6})\s+(.+?)\s*#*\s*$/.exec(lines[i]);
    if (start < 0 && m && slugify(m[2]) === want) { start = i; level = m[1].length; continue; }
    if (start >= 0 && m && m[1].length <= level) return lines.slice(start, i).join("\n");
  }
  return start >= 0 ? lines.slice(start).join("\n") : text;
}

async function toggleTask(path, line) {
  const d = S.docs.get(path);
  const lines = d.text.split("\n");
  if (!lines[line]) return;
  lines[line] = lines[line].replace(/\[( |x|X)\]/, (m, c) => (c === " " ? "[x]" : "[ ]"));
  onDocChange(path, lines.join("\n"));
  await saveDoc(path);
  const pv = S.view && S.view.previewEl;
  if (pv) { const sc = S.view.scrollEl; const top = sc ? sc.scrollTop : 0; const holder = h("div"); pv.replaceWith(holder); renderPreview(holder, path); if (sc) sc.scrollTop = top; }
}

function jumpTo({ line, heading, block, center = false }) {
  const v = S.view;
  if (!v) return;
  if (v.stopScroll) v.stopScroll(); // 가야 할 자리가 따로 있으면 지난 스크롤 자리로 되돌리기를 멈춘다
  if (block) {
    // [[노트#^id]] — 읽기 화면은 data-block-id 요소, 원문은 그 줄
    const el = v.previewEl && v.previewEl.querySelector(`[data-block-id="${CSS.escape(block)}"]`);
    if (el) { el.scrollIntoView({ block: "center" }); el.classList.add("block-flash"); setTimeout(() => el.classList.remove("block-flash"), 1500); return; }
    const text = S.docs.get(v.path)?.text ?? S.index.notes.get(v.path)?.text ?? "";
    const ln = findBlockLine(text, block);
    if (ln < 0) { toast(`블록 ^${block} 을(를) 찾지 못했어요.`, "warn"); return; }
    line = ln;
  }
  if (heading) {
    const want = slugify(heading);
    if (v.previewEl) { const el = v.previewEl.querySelector("#h-" + CSS.escape(want)); if (el) el.scrollIntoView({ block: "start" }); return; }
    const hs = S.index.notes.get(v.path)?.parsed.headings || [];
    const hit = hs.find((x) => slugify(x.text) === want);
    if (hit && v.editor) v.editor.scrollToLine(hit.line);
    return;
  }
  if (line !== undefined) {
    if (v.editor) { if (center) v.editor.clearFind(); v.editor.scrollToLine(line, { center }); }
    else if (v.previewEl) { const el = v.previewEl.querySelector(`[data-line="${line}"]`); if (el) el.scrollIntoView({ block: "center" }); }
  }
}

/** [[링크]] 따라가기 — 없는 노트면 만든다 */
async function openLink(href, fromPath, newTab = false) {
  const [target, sub] = String(href).split("#");
  if (!target) { if (sub) jumpTo(sub.startsWith("^") ? { block: sub.slice(1) } : { heading: sub }); return; }
  let p = S.index.resolve(target, fromPath);
  if (!p) {
    const clean = target.replace(/\.md$/i, "");
    if (/[\\:*?"<>|]/.test(clean)) { toast("이 이름으로는 노트를 만들 수 없어요.", "warn"); return; }
    const path = normPath((clean.includes("/") ? "" : (S.settings.newNoteFolder ? S.settings.newNoteFolder + "/" : "")) + clean + ".md");
    await S.vault.writeText(path, "");
    await refreshFiles();
    p = path;
    toast(`'${noteName(path)}' 노트를 새로 만들었어요.`, "ok");
  }
  if (fileKind(p) === "pdf") { // [[책.pdf#page=3]] → 그 쪽(사용자 2026-10-25)
    const pg = pdfRef(sub).page;
    if (pg) { S.pdfJump = { path: p, page: pg }; rememberFile(p, { page: pg }); }
    await openFile(p, { newTab });
    return;
  }
  await openFile(p, { newTab, heading: sub && !sub.startsWith("^") ? sub : undefined, block: sub && sub.startsWith("^") ? sub.slice(1) : undefined });
}

// ---------- 2차 B: DB 보기·블록 참조·템플릿 단추·즐겨찾기·내보내기 ----------
let dbWriting = 0;
/** 노트 하나를 통째로 고쳐 저장 — 열린 편집기·스냅샷(버전 기록)·자동 동기화가 평소 저장과 똑같이 따라온다. 읽는 사이 볼트를 바꿨으면 아무것도 안 하고 false(그 볼트의 문서가 아니다). */
async function writeNote(path, text) {
  const V = S.v;
  await loadDoc(path);
  if (S.v !== V) return false;
  if (S.view && S.view.path === path && S.view.editor) S.view.editor.setText(text); // onChange → onDocChange
  else onDocChange(path, text);
  const d = S.docs.get(path);
  if (d && d.text !== text) onDocChange(path, text);
  await saveDoc(path);
  if (V.closed && d?.dirty) await V.copy(path, d.text).catch(() => {}); // 쓰는 사이 볼트를 바꿔 저장이 건너뛰어졌다 — 글을 잃지 않게 부른 볼트에 사본으로
  const left = S.docs.get(path);
  if (S.v === V && !S.ws.tabs.some((t) => t.path === path) && left && !left.dirty && !left.hold) S.docs.delete(path); // 보류(d.hold)가 있으면 지키던 바깥 판을 뒤따르는 다시 읽기가 사본으로 남겨야 하니 문서를 둔다
  return true;
}
/** DB 보기의 칸 고치기·보드 끌기 → 그 노트 머리말만 고쳐 저장(SPEC 5절 저장 형식 그대로) */
// 편집을 부른 때의 볼트에서 읽고 그 볼트에만 쓴다 — 대기열도 볼트별(읽는 사이 볼트를 바꾸면 원래 볼트에 저장)
const dbEditors = new WeakMap();
function dbEdit(...args) {
  const vault = S.vault;
  if (!dbEditors.has(vault)) dbEditors.set(vault, createVaultEditor({
    read: async (p) => (vault === S.vault ? S.docs.get(p)?.text : undefined) ?? await vault.readText(p),
    write: async (p, text) => { if (vault !== S.vault) return vault.writeText(p, text); dbWriting++; try { await writeNote(p, text); } finally { dbWriting--; } },
  }));
  return dbEditors.get(vault)(...args);
}
const coverUrls = new Map(); // 볼트 그림 경로 → blob: (갤러리 표지)
function resolveCover(value, notePath) {
  const p = S.index.resolve(String(value).replace(/^!?\[\[|\]\]$/g, ""), notePath);
  if (!p || !IMG_EXT.has(extname(p))) return null;
  if (coverUrls.has(p)) return coverUrls.get(p);
  coverUrls.set(p, null);
  const vault = S.vault;
  vault.read(p).then((bytes) => {
    if (S.vault !== vault) return; // 읽는 사이 볼트가 바뀌면 옛 그림을 새 볼트 캐시에 넣지 않는다
    coverUrls.set(p, URL.createObjectURL(new Blob([bytes], { type: extname(p) === "svg" ? "image/svg+xml" : "image/" + extname(p) })));
    refreshDbViews();
  }, () => {});
  return null;
}
setDbHost({
  getNotes: () => S.index.notes,
  // 저장한 보기는 스스로 다시 그리고, 나머지 보기는 저장이 끝난 다음 차례에 새로 그린다
  onEdit: (path, prop, next, previous) => dbEdit(path, prop, next, previous).then((t) => { setTimeout(refreshDbViews, 0); return t; }),
  onOpen: (path) => openFile(path),
  resolveCover,
  runButton: (spec, fromPath) => runNoteButton(spec, fromPath),
  // 3차 C: 폴더 DB 페이지·인라인 DB 도구 줄이 쓰는 고리
  // vault: 폴더 DB 보기가 연 볼트 — 닫히기 전에 볼트를 바꿔도 남은 설정 저장은 그 볼트에 쓴다
  vault: () => S.vault,
  readText: async (p, vault = S.vault) => (vault === S.vault ? S.docs.get(p)?.text : undefined) ?? await vault.readText(p),
  writeText: async (p, text, vault = S.vault) => { await vault.writeText(p, text); if (vault === S.vault && !S.index.files.has(p)) await refreshFiles(); },
  // 볼트를 바꾼 뒤 남은 옆 창 저장은 그 보기를 연 볼트에만(지금 문서·색인은 안 건드림)
  writeNote: async (p, text, vault = S.vault) => { if (vault !== S.vault) return vault.writeText(p, text); dbWriting++; try { await writeNote(p, text); } finally { dbWriting--; } S.index.setNote(p, text); setTimeout(refreshDbViews, 0); },
  createNote: async (dir, name, text) => {
    const vault = S.vault;
    const path = await createIn(vault, (dir ? dir + "/" : "") + name + ".md", text);
    if (vault !== S.vault) return path;
    S.index.addFile({ path, kind: "file", mtime: Date.now(), size: text.length });
    S.index.setNote(path, text);
    await refreshFiles();
    return path;
  },
  hasFile: (p) => S.index.files.has(p),
  fileMeta: (p) => S.index.files.get(p) || null,
  resolve: (target, from) => S.index.resolve(target, from || ""),
  folders: () => [...(S.index.folders || [])].sort(),
  mkdir: async (p) => { await S.vault.mkdir(p); await refreshFiles(); },
  openFull: (p) => openFile(p),
  toast: (m, kind) => toast(m, kind),
  askText: (title, label, value) => askText(title, label, value, { okLabel: "만들기" }),
  showFolderDb: (folder) => showFolderDbTab(folder),
  // DB 행 메뉴(2026-10-24): 옆 칸·새 탭·휴지통(확인 창, Enter 기본값 없음)·정렬 풀기 확인·앱 우클릭 메뉴
  openBeside: (paths) => openBeside(paths), openTab: (p) => openFile(p, { newTab: true }), trashNotes: (paths) => trashPaths(paths),
  confirm: (title, text, ok) => confirmPlain(title, text, ok), contextMenu: (x, y, items) => contextMenu(x, y, items),
  rerender: (p) => { const pv = S.view && S.view.path === p && S.view.previewEl; if (pv) { const sc = S.view.scrollEl; const top = sc ? sc.scrollTop : 0; const holder = h("div"); pv.replaceWith(holder); renderPreview(holder, p); if (sc) sc.scrollTop = top; } },
  createBodyEditor: (el, { text, path, onChange }) => {
    const ed = createEditor(el, {
      doc: text, onChange,
      suggest: (q) => S.index.suggest(q, 30).map((s) => ({ label: s.alias || s.name, detail: s.alias ? s.name : dirname(s.path), apply: S.index.resolver.linkText(s.path) + (s.alias ? "|" + s.alias : "") })),
      onFollow: (target) => openLink(target, path),
      onFollowErgo: window.__ergo ? followErgoText : undefined, // 단독판(껍데기 없음)은 평소 글처럼
      livePreview: S.settings.livePreview !== false,
      rawEdit: rawEditOn(),
      saveImage: imageSaver(path),
    });
    return { destroy: () => ed.destroy() };
  },
});
/** 3차 C: 폴더 DB 탭 열기(이미 열렸으면 그 탭으로) — 왼쪽 나무·명령·openFolderDb 가 부른다 */
async function showFolderDbTab(folder) {
  const path = DB_TAB + folder;
  let i = S.ws.tabs.findIndex((t) => t.path === path);
  if (i < 0) {
    const cur = S.ws.tabs[S.ws.active];
    if (cur && (cur.path === NEW_TAB || cur.path === HOME_TAB)) { cur.path = path; i = S.ws.active; }
    else { S.ws.tabs.push({ path }); i = S.ws.tabs.length - 1; }
  }
  await showTab(i, true);
  if (isNarrow()) closeDrawers();
  return path;
}

/** 저장 뒤: 열린 DB 보기·이 노트를 끼워 보는 블록을 새로 그린다 */
function afterNoteSaved(path) {
  if (!dbWriting) refreshDbViews();
  refreshEmbedsOf(path);
}
function refreshEmbedsOf(path) {
  const pv = S.view && S.view.previewEl;
  if (!pv || S.view.path === path) return;
  const hits = [...pv.querySelectorAll(".embed-note[data-embed]")].filter((em) => !path || em.dataset.embedPath === path);
  for (const em of hits) { em.querySelector(":scope > .embed-body")?.remove(); }
  if (hits.length) hydrateEmbeds(hits, S.view.path);
}
async function hydrateEmbeds(list, fromPath) {
  const box = document.createElement("div");
  for (const em of list) {
    // hydratePreview 는 el 안의 끼워 보기를 찾으므로 하나씩 임시 상자로 감싸지 않고 부모 기준으로 다시 채운다
    box.replaceChildren();
    const parent = em.parentNode, next = em.nextSibling;
    box.append(em);
    await hydratePreview(box, fromPath, 0);
    if (parent) parent.insertBefore(em, next);
  }
}

/** 새 베이스: 지금 폴더의 노트를 표로 보는 노트(```odb 뼈대)를 만들고 읽기로 연다 */
async function newBase(folder) {
  const dir = folder ?? (S.view && !isSpecial(S.view.path) ? dirname(S.view.path) : targetFolder());
  const path = await newNote(dir, "새 베이스", baseSkeleton(dir));
  const i = S.ws.tabs.findIndex((t) => t.path === path);
  if (i >= 0 && S.ws.tabs[i].mode !== "preview") { S.ws.active = i; await setMode("preview"); }
  return path;
}

/** 템플릿 단추: 템플릿 노트를 읽어 {{title}}·{{date}}·{{time}} 을 채운 새 노트 */
async function runNoteButton(spec, fromPath) {
  const tp = S.index.resolve(spec.template, fromPath) || (S.index.files.has(spec.template) ? spec.template : S.index.files.has(spec.template + ".md") ? spec.template + ".md" : null);
  if (!tp || !isNote(tp)) { toast(`템플릿 '${spec.template}' 을(를) 찾지 못했어요.`, "warn"); return null; }
  const now = new Date();
  const name = buttonNoteName(spec, now);
  const text = fillTemplate(S.docs.get(tp)?.text ?? await S.vault.readText(tp), { title: name, now });
  const path = await newNote(spec.target ?? dirname(fromPath || ""), name, text);
  toast(`'${noteName(path)}' 노트를 템플릿으로 만들었어요.`, "ok");
  return path;
}

/** 블록 링크 복사: 커서(원문) 또는 고른 곳(읽기)의 블록에 ^id 를 달고 [[노트#^id]] 를 클립보드로 */
async function copyBlockLink(embed = false) {
  const v = S.view;
  if (!v || v.kind !== "note" || !isNote(v.path)) { toast("노트를 연 뒤에 써 주세요.", "warn"); return; }
  const d = await loadDoc(v.path);
  let line = -1;
  if (v.editor) { const st = v.editor.view.state; line = st.doc.lineAt(st.selection.main.head).number - 1; }
  else if (v.previewEl) {
    const sel = window.getSelection();
    const node = sel && sel.anchorNode ? (sel.anchorNode.nodeType === 1 ? sel.anchorNode : sel.anchorNode.parentElement) : null;
    const el = node && v.previewEl.contains(node) ? node.closest("[data-line]") : null;
    if (el) line = Number(el.dataset.line);
  }
  if (line < 0) { toast("링크할 블록을 먼저 눌러 주세요.", "warn"); return; }
  let r;
  try { r = ensureBlockId(d.text, line); } catch (e) { toast(e.message, "warn"); return; }
  const link = (embed ? "!" : "") + (r.heading ? `[[${S.index.resolver.linkText(v.path)}#${r.heading}]]` : blockLink(S.index.resolver.linkText(v.path), r.id));
  if (r.text !== d.text) await writeNote(v.path, r.text);
  try { await navigator.clipboard.writeText(link); toast(embed ? `블록 끼움을 복사했어요. 다른 노트에 그대로 붙이면 이 블록이 보여요: ${link}` : `블록 링크를 복사했어요: ${link}`, "ok"); }
  catch { toast(`복사하지 못했어요. 링크: ${link}`, "warn", 8000); }
  return link;
}

/** 내보낼 테마 변수 읽기. 흰 종이는 인쇄와 같은 <html data-print> 를 읽는 동안만 붙여 그 값을 그대로 쓴다(어두운 판은 어둡게 값). 부르는 쪽이 withAppDefaults 로 감싸 화면의 대표색·밝게를 걷는다 */
function exportVars(paper) {
  const had = root.dataset.print;
  if (paper === "white") root.dataset.print = "1";
  try {
    const cs = getComputedStyle(root);
    const vars = {};
    for (const k of ["--bg", "--text", "--text-2", "--text-3", "--accent", "--code-bg", "--quote-bg", "--callout-bg", "--mark", "--hover", "--line-strong", "--line-w",
      "--font", "--font-mono", "--fs-body", "--fs-ui", "--fs-small", "--fs-h1", "--fs-h2", "--fs-h3", "--fs-title", "--w-body", "--w-title", "--lh", "--page-w",
      "--s1", "--s2", "--s3", "--s4", "--s5", "--s6", "--s8", "--s12", "--r", "--r-lg", ...BLOCKS_EXPORT_VARS]) vars[k] = cs.getPropertyValue(k).trim();
    return vars;
  } finally { if (had === undefined) delete root.dataset.print; else root.dataset.print = had; }
}

/** HTML로 내보내기: 읽기 화면을 정화한 HTML 한 파일로 내려받기(스크립트·바깥 주소 없음). paper: "white"(흰 종이)·"dark"(어두운 판) */
async function exportHtml(path, paper = "white") {
  await loadDoc(path);
  const prev = S.view;
  S.view = { kind: "export", path };
  let pv, hydrated;
  try { hydrated = renderPreview(h("div"), path); pv = S.view.previewEl; } // 화면에 붙이지 않은 읽기 화면 한 벌
  finally { S.view = prev; }
  await hydrated; // 끼운 노트 본문·그림을 다 채운 뒤에 직렬화
  for (let i = 0; i < 20 && [...pv.querySelectorAll("img[data-vault-src]")].some((im) => !im.src); i++) await new Promise((r) => setTimeout(r, 50));
  await Promise.all([...pv.querySelectorAll("img")].map((im) => (im.decode ? im.decode().catch(() => {}) : null)));
  const imgSrc = (img) => {
    try {
      if (!img.complete || !img.naturalWidth) return null;
      const c = document.createElement("canvas");
      c.width = img.naturalWidth; c.height = img.naturalHeight;
      c.getContext("2d").drawImage(img, 0, 0);
      return c.toDataURL("image/png");
    } catch { return null; }
  };
  const bodyHtml = serializeSafe(pv, { imgSrc, skip: (el) => el.classList && (el.classList.contains("copy-code") || el.classList.contains("page-controls") || el.classList.contains("odb-toolbar") || el.classList.contains("odb-status") || el.classList.contains("home-actions") || el.classList.contains("home-block-warn")) }); // 홈 블록은 그 시점 목록을 정적으로(누르는 단추 줄은 뺌)
  const vars = withAppDefaults(() => exportVars(paper)); // 내보내기는 화면의 대표색·테마(밝게)와 무관
  saveExportPaper(localStorage, paper); // 마지막 고른 용지를 기억(메뉴 체크 표시)
  const html = exportDocument({ title: noteName(path), bodyHtml, vars, css: EXPORT_CSS + BLOCKS_EXPORT_CSS });
  const url = URL.createObjectURL(new Blob([html], { type: "text/html;charset=utf-8" }));
  const a = h("a", { href: url, download: exportFileName(noteName(path)) });
  document.body.append(a); a.click(); a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  S.lastExport = { name: exportFileName(noteName(path)), size: html.length, html };
  toast(`'${exportFileName(noteName(path))}' 로 내보냈어요.`, "ok");
  return html;
}
const exportHtmlWaiting = (path, paper) => { const stop = waitAfter("내보내는 중…"); return exportHtml(path, paper).finally(stop); };

/** PDF로 인쇄: 읽기 화면으로 바꾼 뒤 브라우저 인쇄(대상 'PDF로 저장') — 인쇄 동안만 흰 종이 색(<html data-print>, theme.css·tokens.css) */
async function printNote() {
  const t = S.ws.tabs[S.ws.active];
  if (t && isNote(t.path) && t.mode !== "preview") await setMode("preview");
  const release = holdAppDefaults(); // 인쇄 결과는 화면의 테마·대표색과 무관 — 인쇄가 끝나는 때(afterprint, 비동기)까지 걷어 둔다(R0662 N1)
  root.dataset.print = "1";
  const back = () => { delete root.dataset.print; release(); window.removeEventListener("afterprint", back); };
  window.addEventListener("afterprint", back);
  await refreshInkImages(null); // 필기 그림은 흰 종이용 원래 색으로 바꿔 둔 뒤 인쇄
  setTimeout(() => { window.print(); setTimeout(back, 0); }, 50);
}

// ---------- 오른쪽 판 ----------
let rightGraph = null;
const RIGHT_TABS = [["backlinks", "link", "백링크"], ["outgoing", "link-out", "나가는 링크"], ["tags", "tags", "태그"], ["outline", "outline", "개요"], ["local", "graph", "지역 그래프"]];
function showRight(view) {
  S.ws.right = view; S.ws.hideRight = false;
  if (shell) {
    const hidden = shell.classList.contains("no-right") || (isNarrow() && !shell.classList.contains("show-right"));
    shell.classList.remove("no-right");
    if (isNarrow()) { closeDrawers(); shell.classList.add("show-right"); }
    if (hidden) slideIn(rightEl.parentElement, "slide-right");
  }
  saveWorkspace();
  renderRight();
}
function refreshRightGraph() { if (rightGraph) rightGraph.draw(); }
/** 열린 그래프(전체·오른쪽 지역)를 다시 그린다 — 캔버스는 그릴 때 CSS 변수를 읽어 칠하므로 테마·대표색이 바뀌면 다시 그려야 새 색이 된다 */
function redrawGraphs() { refreshRightGraph(); if (S.view && S.view.graph) S.view.graph.draw(); }
onColorsApplied(() => window.__ergoSettingsChanged?.()); // 대표색이 어디서 바뀌어도(런처·다른 창·설정 탭) 설정 탭 대표색 줄이 따라온다(나2 1회차 3)
onColorsApplied(redrawGraphs); // 테마·대표색을 반영하는 한 곳(appcolor.js applyColors) 뒤에 불린다 — 타이머·감시 없음(R0662 N2·C1)

function renderRight() {
  if (!rightEl) return;
  const cur = S.view && !isSpecial(S.view.path) ? S.view.path : null;
  const tabs = h("div", { class: "pane-head right-tabs", role: "group", "aria-label": "오른쪽 칸 고르기" },
    ...RIGHT_TABS.map(([k, ic, label]) => iconBtn(ic, label, () => showRight(k), { "aria-pressed": String(S.ws.right === k), data: { view: k } })));
  if (S.ws.right === "local") {
    if (rightGraph && rightEl.contains(rightGraph.wrap)) { rightGraph.refresh(); rightEl.firstChild.replaceWith(tabs); return; }
    if (rightGraph) rightGraph.destroy();
    const wrap = h("div", { class: "pane-body graph-host" });
    rightEl.replaceChildren(tabs, wrap);
    rightGraph = new GraphView(wrap, { local: true, input: (gs) => graphInputFor(gs, S.view && !isSpecial(S.view.path) ? S.view.path : null), center: () => (S.view && !isSpecial(S.view.path) ? S.view.path : null), onOpen: (id) => openGraphNode(id), settings: S.ws.localGraph, saveSettings: (s) => { S.ws.localGraph = s; saveWorkspace(); }, ...graphShared });
    return;
  }
  if (rightGraph) { rightGraph.destroy(); rightGraph = null; }
  const body = h("div", { class: "pane-body" });
  let tools = null;
  if (S.ws.right === "tags") tools = renderTagPane(body);
  else if (!cur || !S.index.files.has(cur)) body.append(h("div", { class: "empty", text: "노트를 열면 여기에 보여요." }));
  else if (S.ws.right === "outline") tools = renderOutline(body, cur);
  else if (S.ws.right === "outgoing") tools = renderOutgoing(body, cur);
  else tools = renderBacklinks(body, cur);
  rightEl.replaceChildren(tabs, tools || toolRow(), body);
}

/** 백링크 칸 줄 하나(노트 이름 + 맞은 줄) */
function mentionItem(src, lines, extra) {
  const b = h("button", { type: "button", class: "list-item mention", on: { click: () => openFile(src, { line: lines[0]?.line, newTab: false }) } },
    h("div", { class: "title" }, noteName(src), h("span", { class: "count", text: String(lines.length) })));
  if (!S.ws.backCollapsed) for (const l of lines.slice(0, 3)) b.append(h("div", { class: "snip quote", text: l.text }));
  if (extra) b.append(extra);
  return b;
}

function sortMentions(list) {
  const out = [...list];
  if (S.ws.backSort === "count") out.sort((a, b) => b.lines.length - a.lines.length || noteName(a.source).localeCompare(noteName(b.source)));
  else if (S.ws.backSort === "name-desc") out.sort((a, b) => noteName(b.source).localeCompare(noteName(a.source)));
  else out.sort((a, b) => noteName(a.source).localeCompare(noteName(b.source)));
  return out;
}

function renderBacklinks(body, path) {
  const f = (S.backFilter || "").trim().toLowerCase();
  const keep = (x) => !f || noteName(x.source).toLowerCase().includes(f) || x.lines.some((l) => l.text.toLowerCase().includes(f));
  const back = sortMentions(S.index.backlinks(path).filter(keep));
  const unlinked = isNote(path) ? sortMentions(S.index.unlinkedMentions(path).filter(keep)) : [];
  const head = (label, n, open, toggle) => h("button", { type: "button", class: "section-head", "aria-expanded": String(open), on: { click: toggle } },
    h("span", { class: "twist" }, icon(open ? "chev-down" : "chev")), h("span", { class: "grow", text: label }), h("span", { class: "count", text: String(n) }));
  body.append(head("링크된 언급", back.length, !S.ws.backHideLinked, () => { S.ws.backHideLinked = !S.ws.backHideLinked; saveWorkspace(); renderRight(); }));
  if (!S.ws.backHideLinked) {
    const l1 = h("div", { class: "list" });
    for (const b of back) l1.append(mentionItem(b.source, b.lines));
    if (!back.length) l1.append(h("div", { class: "empty", text: "백링크를 찾지 못했어요." }));
    body.append(l1);
  }
  body.append(head("링크되지 않은 언급", unlinked.length, !!S.ws.unlinkedOpen, () => { S.ws.unlinkedOpen = !S.ws.unlinkedOpen; saveWorkspace(); renderRight(); }));
  if (S.ws.unlinkedOpen) {
    const l2 = h("div", { class: "list" });
    for (const u of unlinked) {
      const link = h("button", { type: "button", class: "btn small", on: { click: (e) => { e.stopPropagation(); linkMention(u.source, path, u.lines[0]); } } }, "링크로 바꾸기");
      l2.append(mentionItem(u.source, u.lines, link));
    }
    if (!unlinked.length) l2.append(h("div", { class: "empty", text: "없어요." }));
    body.append(l2);
  }
  const filterBox = S.backFilterOpen ? h("input", { class: "input tool-input", type: "search", value: S.backFilter || "", placeholder: "언급 거르기", "aria-label": "언급 거르기" }) : null;
  if (filterBox) {
    filterBox.addEventListener("input", debounce(() => { S.backFilter = filterBox.value; renderRight(); const nb = rightEl.querySelector(".tool-input"); if (nb) { nb.focus(); nb.setSelectionRange(nb.value.length, nb.value.length); } }, 200));
    setTimeout(() => { if (document.activeElement === document.body) filterBox.focus(); }, 0);
  }
  return h("div", { class: "tool-wrap" }, toolRow(
    iconBtn(S.ws.backCollapsed ? "expand" : "collapse", S.ws.backCollapsed ? "줄 미리보기 펴기" : "줄 미리보기 접기", () => { S.ws.backCollapsed = !S.ws.backCollapsed; saveWorkspace(); renderRight(); }),
    iconBtn("sort", "정렬", (e) => {
      const r = e.currentTarget.getBoundingClientRect();
      contextMenu(r.left, r.bottom + 4, [["name", "이름 (가→하)"], ["name-desc", "이름 (하→가)"], ["count", "언급 많은 순"]].map(([k, label]) => ({ label, checked: (S.ws.backSort || "name") === k, run: () => { S.ws.backSort = k; saveWorkspace(); renderRight(); } })));
    }),
    iconBtn("search", "언급 거르기", () => { S.backFilterOpen = !S.backFilterOpen; if (!S.backFilterOpen) S.backFilter = ""; renderRight(); }, { "aria-pressed": String(!!S.backFilterOpen) })), filterBox);
}

function renderOutgoing(body, path) {
  const out = S.index.outgoing(path);
  body.append(h("div", { class: "section-head static" }, h("span", { class: "grow", text: "나가는 링크" }), h("span", { class: "count", text: String(out.length) })));
  const l3 = h("div", { class: "list" });
  for (const o of out) {
    l3.append(h("button", { type: "button", class: "list-item", on: { click: () => openLink(o.target, path) } },
      h("div", { class: "title" }, h("span", { class: o.resolved ? "" : "unresolved", text: o.resolved ? noteName(o.resolved) : o.target }), o.resolved ? null : h("span", { class: "badge warn", text: "없는 노트" }), h("span", { class: "count", text: String(o.count) }))));
  }
  if (!out.length) l3.append(h("div", { class: "empty", text: "이 노트에는 링크가 없어요." }));
  body.append(l3);
  return toolRow(h("span", { class: "tool-label", text: "누르면 열고, 없는 노트는 새로 만들어요" }));
}

function renderTagPane(body) {
  const tags = [...S.index.tagCounts()];
  if (S.ws.tagSort === "name") tags.sort((a, b) => a.tag.localeCompare(b.tag));
  else tags.sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag));
  for (const t of tags) {
    body.append(h("button", { type: "button", class: "tag-row", on: { click: () => searchFor("tag:#" + t.tag) } }, h("span", { class: "grow", text: "#" + t.tag }), h("span", { class: "count", text: String(t.count) })));
  }
  if (!tags.length) body.append(h("div", { class: "empty", text: "아직 태그가 없어요. 노트에 #태그 나 머리말 tags: 를 적어 보세요." }));
  return toolRow(
    h("span", { class: "tool-label grow", text: `태그 ${tags.length}개` }),
    iconBtn("sort", "정렬", (e) => {
      const r = e.currentTarget.getBoundingClientRect();
      contextMenu(r.left, r.bottom + 4, [["count", "많이 쓴 순"], ["name", "이름 순"]].map(([k, label]) => ({ label, checked: (S.ws.tagSort || "count") === k, run: () => { S.ws.tagSort = k; saveWorkspace(); renderRight(); } })));
    }));
}

async function linkMention(src, target, hit) {
  try {
    const d = await loadDoc(src);
    const name = noteName(target);
    const text = d.text;
    const i = text.slice(hit.start, hit.end).toLowerCase() === name.toLowerCase() ? hit.start : -1;
    if (i < 0) { toast("그 자리를 찾지 못했어요. 노트가 바뀌었을 수 있어요.", "warn"); return; }
    const orig = text.slice(hit.start, hit.end);
    const link = "[[" + S.index.resolver.linkText(target) + (orig !== S.index.resolver.linkText(target) ? "|" + orig : "") + "]]";
    onDocChange(src, text.slice(0, hit.start) + link + text.slice(hit.end));
    await saveDoc(src);
    await reloadDoc(src);
    renderRight();
    toast("링크로 바꿨어요.", "ok");
  } catch (e) { toast("바꾸지 못했어요: " + e.message, "err"); }
}

function renderOutline(body, path) {
  const text = S.docs.get(path)?.text ?? S.index.notes.get(path)?.text ?? "";
  const wc = wordCount(text);
  const hs = S.index.notes.get(path)?.parsed.headings || [];
  if (!hs.length) body.append(h("div", { class: "empty", text: "제목(#)이 없어요." }));
  const min = hs.reduce((m, x) => Math.min(m, x.level), 6);
  for (const x of hs) {
    const b = h("button", { type: "button", class: "outline-item", title: x.text, on: { click: () => jumpTo({ line: x.line }) } }, x.text);
    b.style.paddingLeft = `calc(var(--s4) + ${(x.level - min)} * var(--s6))`;
    body.append(b);
  }
  return toolRow(h("span", { class: "tool-label num", text: `낱말 ${wc.words.toLocaleString()} · 글자 ${wc.chars.toLocaleString()}` }));
}

// ---------- 빠른 이동·명령 ----------
function palette({ placeholder, items, onPick, emptyText }) {
  const input = h("input", { class: "input", placeholder, "aria-label": placeholder });
  const list = h("div", { class: "palette-list", role: "listbox" });
  let sel = 0, cur = [];
  const draw = () => {
    cur = items(input.value);
    sel = Math.min(sel, Math.max(0, cur.length - 1));
    list.replaceChildren(...cur.map((it, i) => {
      const el = h("div", { class: "palette-item", role: "option", "aria-selected": String(i === sel) }, it.icon ? icon(it.icon) : null, h("span", { text: it.label }), it.sub ? h("span", { class: "sub", text: it.sub }) : null);
      el.addEventListener("mousedown", (e) => { e.preventDefault(); pick(i); });
      return el;
    }));
    if (!cur.length) list.append(h("div", { class: "empty", text: emptyText }));
    list.children[sel]?.scrollIntoView({ block: "nearest" });
  };
  let finishFn = null;
  const pick = (i) => { const it = cur[i]; if (!it) return; finishFn(null); onPick(it, input.value); };
  input.addEventListener("input", () => { sel = 0; draw(); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(cur.length - 1, sel + 1); draw(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); draw(); }
    else if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); e.stopPropagation(); pick(sel); }
  });
  const body = h("div", {}, input, list);
  dialog({ body, buttons: [], className: "palette", onOpen: (box, finish) => { finishFn = finish; box.querySelector(".dialog-body").style.padding = "0"; box.querySelector(".dialog-foot").remove(); input.focus(); draw(); } });
}

function quickSwitcher() {
  if (!S.vault) return;
  palette({
    placeholder: "노트 이름으로 찾아 열기",
    emptyText: "찾은 노트가 없어요.",
    items: (q) => {
      const res = S.index.suggest(q, 40).map((s) => ({ label: s.alias ? `${s.alias} → ${s.name}` : s.name, sub: dirname(s.path), path: s.path, icon: isCanvas(s.path) ? "canvas" : "note" }));
      if (q.trim() && !res.some((r) => r.label.toLowerCase() === q.trim().toLowerCase())) res.push({ label: `'${q.trim()}' 새 노트 만들기`, create: q.trim(), icon: "plus" });
      return res;
    },
    onPick: (it) => { if (it.create) newNote(undefined, it.create.replace(/[\\/:*?"<>|#^[\]]/g, " ").trim()); else openFile(it.path); },
  });
}

/** 명령 팔레트 → 지금 노트 커서 자리에 카드(읽기 상태면 편집으로 바꾼 뒤) */
function cardCommand(id) {
  const ed = S.view && S.view.editor;
  if (!ed || !ed.view) { toast("노트를 연 뒤에 넣을 수 있어요."); return; }
  if (!ed.editing) ed.setEditing(true);
  setTimeout(() => insertCard(ed.view, id), 0); // 팔레트가 닫히고 포커스가 돌아온 뒤
}

// ---------- S펜 필기 칸(사용자 2026-12-01) ----------
// 저장: 노트 첨부 폴더(그림 붙여넣기와 같은 규칙)의 `필기-<시각>.svg` + 노트에 ![[…]]. 펜을 뗀 뒤 자동 저장은 inkpad.js, 쓰기는 볼트 write(원자 저장)·동기화 예약만.
/** 노트에 필기 칸 끼움 한 줄 넣기: 편집기가 있으면 커서(열 때 자리) 줄 아래에 빈 줄을 띄워, 없으면 글 맨 끝에 */
async function insertEmbedLine(note, link, at) {
  const ed = S.view && S.view.path === note && S.view.editor && S.view.editor.view;
  if (ed) {
    const st = ed.state, ln = st.doc.lineAt(Math.min(at ?? st.selection.main.head, st.doc.length));
    const text = (ln.text.trim() ? "\n\n" : "\n") + "![[" + link + "]]\n"; // 앞뒤를 빈 줄로 띄운다 — 한 줄짜리 문단이어야 편집기에서도 그림 카드로 보인다
    ed.dispatch({ changes: { from: ln.to, insert: text }, userEvent: "input.paste" });
    return;
  }
  await loadDoc(note);
  const t = S.docs.get(note).text;
  await writeNote(note, t + (!t ? "" : t.endsWith("\n") ? "\n" : "\n\n") + "![[" + link + "]]\n");
  const pv = S.view && S.view.path === note && S.view.previewEl;
  if (pv) { const holder = h("div"); pv.replaceWith(holder); renderPreview(holder, note); }
}
/** 화면용 필기 그림 주소. 어둡게 테마(인쇄 아님)에서는 어두운 획 색을 밝혀 보이게 한다 — 저장한 파일은 그대로(js/ink.js displayColor). 필기 자료로 못 읽으면 null */
const inkDark = () => root.dataset.theme !== "light" && root.dataset.print === undefined;
function inkImageUrl(bytes) {
  const doc = svgToInk(new TextDecoder().decode(bytes)), dark = inkDark();
  return doc ? { url: URL.createObjectURL(new Blob([inkToSvg(doc, { dark })], { type: "image/svg+xml" })), dark } : null;
}
/** 필기 그림을 새로 읽어 바꾼다: path 가 있으면 그 파일만(고친 뒤), 없으면 테마·인쇄 상태가 바뀐 그림만. 다 바뀐 뒤(그림 읽기 끝)에 풀린다 */
async function refreshInkImages(path) {
  const jobs = [];
  for (const img of document.querySelectorAll("img.ink-embed")) {
    if (path ? img.dataset.inkPath !== path : (img.dataset.inkDark === "1") === inkDark()) continue;
    jobs.push((async () => {
      try {
        const u = inkImageUrl(await S.vault.read(img.dataset.inkPath));
        if (!u) return;
        const old = img.src; img.src = u.url; img.dataset.inkDark = u.dark ? "1" : "";
        if (old.startsWith("blob:")) URL.revokeObjectURL(old);
        await img.decode().catch(() => {});
      } catch { /* 그림은 다음에 노트를 열 때 다시 읽는다 */ }
    })());
  }
  await Promise.all(jobs);
}
new MutationObserver(() => { refreshInkImages(null); }).observe(root, { attributes: true, attributeFilter: ["data-theme", "data-print"] });
async function runInk({ note, path, doc, at }) {
  const vault = S.vault, same = () => { if (S.vault !== vault) throw new Error("볼트가 바뀌어 저장하지 못했어요"); };
  const env = { vault, notePath: note, rule: S.settings.attachmentFolder, refresh: refreshFiles, linkText: (p) => S.index.resolver.linkText(p) };
  const r = await openInk({
    path, doc, name: path ? basename(path) : `새 필기 칸 · ${basename(note)}`,
    saveNew: async (bytes) => { same(); const s = await saveAttachment(bytes, inkName(), env); await insertEmbedLine(note, s.link, at); scheduleAutoSync(); return s.path; },
    saveAt: async (p, bytes) => { same(); await vault.write(p, bytes); scheduleAutoSync(); },
  });
  if (S.vault !== vault || !r.path) return;
  if (r.changed) { await refreshFiles(); await refreshInkImages(r.path); }
}
/** 필기 칸 넣기: 지금 노트에 새 칸(첫 획을 쓸 때 파일을 만들고 끼움을 넣는다) */
function inkNew() {
  const note = S.view && isNote(S.view.path) && !isSpecial(S.view.path) ? S.view.path : null;
  if (!note) { toast("노트를 연 뒤에 필기 칸을 넣을 수 있어요."); return; }
  if (inkOpen()) return;
  const ed = S.view.editor && S.view.editor.view;
  return runInk({ note, path: null, doc: null, at: ed ? ed.state.selection.main.head : null });
}
/** 노트에 끼운 필기 칸을 눌러 이어 쓰기 */
async function inkEdit(path) {
  if (inkOpen()) return;
  try {
    const doc = svgToInk(new TextDecoder().decode(await S.vault.read(path)));
    if (!doc) { toast("이 그림은 필기 칸이 아니라서 이어 쓸 수 없어요.", "warn"); return; }
    await runInk({ note: S.view && S.view.path, path, doc, at: null });
  } catch (e) { toast("필기 칸을 열지 못했어요: " + (e.message || e), "err"); }
}
document.addEventListener("click", (e) => {
  if (!inkAvailable() || !(e.target instanceof Element)) return;
  const img = e.target.closest("img.ink-embed");
  if (!img || !img.dataset.inkPath) return;
  e.preventDefault(); e.stopPropagation();
  inkEdit(img.dataset.inkPath);
}, true);

/** [링크 복사] — 지금 노트(커서가 제목 줄이면 그 제목까지)의 `[이름](ergo://note/…)` 를 클립보드로. 링크 글자는 껍데기(`ergo_link_of`)가 만든다 */
async function copyErgoLink() {
  const v = S.view;
  if (!v || v.kind !== "note" || !isNote(v.path)) { toast("노트를 연 뒤에 써 주세요.", "warn"); return; }
  let heading = null;
  if (v.editor) { const st = v.editor.view.state; heading = headingOf(st.doc.lineAt(st.selection.main.head).text); }
  let uri;
  try { uri = await linkOf(window, v.path, heading, S.meta?.name); } catch (e) { toast(`링크를 만들지 못했어요: ${(e && e.message) || e}`, "warn", 6000); return; }
  if (!uri) return;
  const md = mdLink(heading ? `${noteLabel(v.path)} › ${heading}` : noteLabel(v.path), uri);
  try { await navigator.clipboard.writeText(md); toast(`링크를 복사했어요. 패드·허브·노트에 붙여 넣으면 여기로 돌아와요: ${md}`, "ok"); }
  catch { toast(`복사하지 못했어요. 링크: ${md}`, "warn", 8000); }
}

/** [허브 할 일 만들기](명령 팔레트, 설계 N3) — 제목 상자 하나를 묻고, 지금 노트(커서가 제목 줄이면 그 제목)로 가는 링크를 붙인 허브 할 일을 껍데기 `ergo_task_new` 로 만든다. 허브 탭이 닫혀 있어도 된다 */
async function createHubTask() {
  const v = S.view;
  if (!v || v.kind !== "note" || !isNote(v.path)) { toast("노트를 연 뒤에 써 주세요.", "warn"); return; }
  let heading = null;
  if (v.editor) { const st = v.editor.view.state; heading = headingOf(st.doc.lineAt(st.selection.main.head).text); }
  const label = heading ? `${noteLabel(v.path)} › ${heading}` : noteLabel(v.path);
  const title = await askText("허브 할 일 만들기", "할 일 제목", label, { okLabel: "만들기" });
  if (title === null || !String(title).trim()) return;
  try {
    const uri = await linkOf(window, v.path, heading, S.meta?.name);
    if (!uri) return;
    await window.__ergo.invoke("ergo_task_new", { title: String(title).trim(), note: "", links: [{ uri, title: label }] });
    toast("허브에 할 일을 만들었어요. 할 일 상자의 붙임에서 이 노트로 돌아와요.", "ok");
  } catch (e) { toast(`할 일을 만들지 못했어요: ${(e && e.message) || e}`, "warn", 6000); }
}

/** 링크 카드의 [새 값으로] — 지금 노트의 그 링크 이름표만 고쳐 쓴다(한 번의 편집: 이름표 하나 = 되돌리기 한 번). 같은 링크가 여럿이면 모두 고친다. 고쳤으면 true */
async function applyNewLinkValue({ uri, label }) {
  const v = S.view;
  if (!v || v.kind !== "note" || !isNote(v.path)) { toast("노트를 연 뒤에 써 주세요.", "warn"); return false; }
  await loadDoc(v.path);
  const d = S.docs.get(v.path);
  if (!d) return false;
  const r = replaceLinkLabel(d.text, uri, label);
  if (!r.count) { toast("이 노트에서 그 링크를 찾지 못했어요. 다른 노트의 글이면 그 노트에서 눌러 주세요.", "warn", 6000); return false; }
  if (!(await writeNote(v.path, r.text))) return false;
  toast(`링크 이름표를 새 값으로 고쳤어요 (${r.count}곳)`, "ok");
  return true;
}

/** 껍데기가 건넨 링크(`window.__ergoLink`)로 그 노트(·제목)를 연다. 없는 노트는 만들지 않고 알린다(`[[링크]]` 와 달리 건너가기는 자료를 늘리지 않는다) */
async function openErgoLink(v) {
  const path = v && typeof v.path === "string" ? v.path : "";
  if (!path) return;
  if (!S.vault) { toast("볼트를 연 뒤에 링크를 다시 눌러 주세요.", "warn"); return; }
  // 볼트 이름은 폴더 이름·기기마다 달라지는 불안정한 이름이다 — 이름이 달라도 지금 볼트에 그 경로가 있으면 열고 작게 알린다. 경로가 없을 때만 다른 볼트로 안내한다(연동.md §11)
  if (!findNote(S.index.files, path)) await refreshFiles(); // 방금 동기화로 들어온 파일일 수 있다
  const found = findNote(S.index.files, path); // 링크는 NFC 로 오는데 맥에서 온 볼트의 파일 이름은 NFD 일 수 있다 — 둘 다 맞춰 본다
  const out = ergoOutcome(v.vault, S.meta?.name, !!found);
  if (!out.open) { toast(out.note || `이 볼트에 '${path}' 노트가 없어요.`, "warn", 6000); return; }
  if (out.note) toast(out.note, "info", 5000);
  await openFile(found, { newTab: true, heading: v.heading || undefined, find: typeof v.find === "string" ? v.find : undefined });
}

function commands() {
  const cur =() => (S.view && !isSpecial(S.view.path) ? S.view.path : null);
  return [
    ...(recovery ? [{ label: "복구 후보", icon: "history", run: () => recovery.show() }] : []),
    { label: "새 노트", key: "Ctrl+N", icon: "plus", run: () => newNote() },
    { label: "읽기·편집 바꾸기", icon: "edit", run: toggleEditing },
    { label: "속성 추가", key: "Ctrl+;", icon: "plus", run: () => propsCommand() },
    ...(inkAvailable() ? [{ label: "필기 칸 넣기 (S펜)", icon: "rename", run: () => inkNew() }] : []),
    { label: "카드 넣기", icon: "plus", run: () => cardCommand("card") },
    { label: "페이지 카드 넣기", icon: "plus", run: () => cardCommand("card-page") },
    { label: "새 폴더", icon: "folder", run: () => newFolder("") },
    { label: "새 캔버스", icon: "canvas", run: () => newCanvas() },
    { label: "새 베이스(DB 보기)", icon: "base", run: () => newBase() },
    { label: "새 DB(폴더 = DB 페이지)", icon: "base", run: () => newFolderDb(cur() ? dirname(cur()) : (S.view && S.view.folder) || "") },
    { label: "이 폴더를 DB 로 열기", icon: "base", run: () => openFolderDb(cur() ? dirname(cur()) : (S.view && S.view.folder) || "") },
    { label: "블록 링크 복사", icon: "link", run: () => copyBlockLink() },
    ...(embedded(window) ? [{ label: "링크 복사 (ErgoDesigner 링크)", icon: "link", run: () => copyErgoLink() }, { label: "허브 할 일 만들기", icon: "plus", run: () => createHubTask() }] : []), // 명령 팔레트에도(설계 N3, R0726 · 2단계 허브 할 일 만들기)
    { label: "블록 끼움 복사(동기 블록)", icon: "link", run: () => copyBlockLink(true) },
    ...EXPORT_PAPERS.map(([k, label]) => ({ label: "HTML로 내보내기 · " + label, icon: "link-out", run: () => cur() && isNote(cur()) && exportHtmlWaiting(cur(), k) })),
    { label: "PDF로 인쇄", icon: "file", run: () => cur() && isNote(cur()) && printNote() },
    { label: "즐겨찾기·최근 보기", icon: "bookmark", run: () => showSide("bookmarks") },
    { label: "빠른 이동", key: "Ctrl+O", icon: "search", run: quickSwitcher },
    { label: "볼트에서 찾기", key: "Ctrl+Shift+F", icon: "search", run: () => showSide("search") },
    { label: "태그 보기", icon: "tags", run: () => showRight("tags") },
    { label: "책갈피 보기", icon: "bookmark", run: () => showSide("bookmarks") },
    { label: "숨긴 페이지 보기", icon: "eye", run: () => showSide("hidden") },
    { label: "지금 노트 목록에서 숨기기·풀기", icon: "eye", run: () => cur() && hidePages([cur()], !S.settings.hiddenPages.includes(cur())) },
    { label: rawEditOn() ? "원문 수정 끄기" : "원문 수정 켜기", icon: "edit", run: () => { const on = !rawEditOn(); setRawEditPref(on); toast(on ? "원문 수정을 켰어요 — 색 속성·카드·열 원문도 커서가 가면 보여요." : "원문 수정을 껐어요 — 색 속성·카드·열 원문은 '원문 고치기'로만 열어요.", "info", 3000); } },
    { label: "지금 노트 책갈피 넣기·빼기", icon: "bookmark", run: () => cur() && toggleBookmark(cur()) },
    { label: "백링크 보기", icon: "link", run: () => showRight("backlinks") },
    { label: "나가는 링크 보기", icon: "link-out", run: () => showRight("outgoing") },
    { label: "개요 보기", icon: "outline", run: () => showRight("outline") },
    { label: "새 탭", key: "Ctrl+T", icon: "plus", run: newTab },
    { label: "뒤로", key: "Alt+←", icon: "back", run: () => goHistory(-1) },
    { label: "앞으로", key: "Alt+→", icon: "forward", run: () => goHistory(1) },
    { label: "왼쪽 칸 접기·펴기", icon: "panel-left", run: toggleSide },
    { label: "오른쪽 칸 접기·펴기", icon: "panel-right", run: toggleRight },
    { label: "지금 파일 탐색기에서 보이기", icon: "locate", run: revealActive },
    { label: "전체 폭 켜기·끄기", icon: "wide", run: () => cur() && isNote(cur()) && toggleWide(cur()) },
    { label: "도움말·단축키", icon: "help", run: helpDialog },
    { label: "그래프 열기", icon: "graph", run: openGraphTab },
    { label: "지역 그래프 보기", icon: "graph", run: () => showRight("local") },
    { label: "원문 보기 켜기·끄기", key: "Ctrl+E", icon: "edit", run: () => { const t = S.ws.tabs[S.ws.active]; if (t) setMode(t.mode === "raw" ? "source" : "raw"); } },
    { label: "잠금(읽기 전용) 켜기·끄기", icon: "lock", run: () => { const t = S.ws.tabs[S.ws.active]; if (t) setMode(t.mode === "preview" ? "source" : "preview"); } },
    { label: "홈", icon: "home", run: openHome },
    { label: "찾기", key: "Ctrl+P", icon: "search", run: openFinder },
    { label: "오늘 페이지", icon: "note", run: () => openToday() },
    { label: "하위 페이지 추가", icon: "plus", run: () => cur() && isNote(cur()) && newSubpage(cur()) },
    { label: "지금 탭 닫기", key: "Ctrl+W", icon: "x", run: () => S.ws.active >= 0 && closeTab(S.ws.active) },
    { label: "지금 탭 고정·고정 풀기", icon: "tag", run: () => S.ws.active >= 0 && togglePin(S.ws.tabs[S.ws.active]) },
    { label: "지금 노트 이름 바꾸기", key: "F2", icon: "rename", run: () => cur() && renamePrompt(cur()) },
    { label: "지금 노트 휴지통으로", icon: "trash", run: () => cur() && trashPath(cur()) },
    { label: "파일 복구(이 기기 스냅샷)", icon: "history", run: () => cur() && snapshotDialog(cur()) },
    { label: "서버 판 기록", icon: "history", run: () => cur() && serverHistoryDialog(cur()) },
    { label: "지금 동기화", icon: "sync", run: () => syncNow() },
    { label: "동기화 판 열기", icon: "sync", run: () => showSide("sync") },
    { label: "설정", icon: "settings", run: openSettings },
    { label: "볼트 바꾸기", icon: "folder-open", run: startScreen },
  ];
}

// ErgoDesigner 탭 안(R0746 나3): 명령 목록을 껍데기 팔레트(Ctrl+K)에 알리고, 고른 명령을 여기서 실행한다. 이름표(id)는 명령 이름 — 껍데기는 id 만 안다.
// 노트 자체 팔레트(Ctrl+Shift+P·[명령] 단추)는 탭 안에서 같은 껍데기 팔레트를 연다. 볼트가 열리기 전에는 목록이 비어 있다.
// 이름표(id)는 명령 이름 그대로 — 단 '설정'만 껍데기 설정 탭의 문(R0746 나2)이 쓰는 고정 이름표 `settings`
const ergoCmdId = (c) => (c.label === "설정" ? "settings" : c.label);
// 명령 목록의 상태: booting(시작 중 — 아직 아무것도 모름, 빈 목록) · loading(볼트를 여는 중 — 빈 목록) · start(시작 화면 — 설정 문만, 누르면 '먼저 볼트를 여세요') · ready(볼트·설정·화면 준비 끝 — 전체 목록)
let ergoCmdState = "booting";
function setErgoCmdState(s) { ergoCmdState = s; window.__ergoCommandsChanged?.(); window.__ergoSettingsChanged?.(); }
window.__ergoCommands = () => (ergoCmdState === "ready" && S.vault ? commands().map((c) => ({ id: ergoCmdId(c), title: c.label, key: c.key })) : ergoCmdState === "start" ? [{ id: "settings", title: "설정" }] : []);
window.__ergoRun = (id) => {
  if (ergoCmdState === "start") { if (id === "settings") toast("먼저 볼트를 여세요 — 설정은 볼트마다 있어요", "info"); return; }
  const c = ergoCmdState === "ready" && S.vault && commands().find((x) => ergoCmdId(x) === id);
  if (c) c.run();
};

// 고치기 창이 죽은 뷰(창이 열린 사이 노트가 바뀌어 편집기가 부서짐)에 저장하려 하면 조용히 버리지 않고 알린다 — blocks/diagram-edit.js 가 이 이벤트를 쏜다
document.addEventListener("diagram-save-lost", () => toast("도식 고친 내용을 노트에 쓰지 못했어요 — 창이 열린 사이 노트가 바뀌었어요.", "warn", 8000));

/** 겹창 닫기 — 닫았으면 true. 고치기 창은 바뀐 글을 저장하고 닫히고, 필기 칸은 저장하고 닫힌다(둘 다 Esc 와 같은 길) */
function closeOverlays() {
  if (closeDiagramOverlay() || closeInk()) return true;
  if (popoverOpen()) { closePopover(); return true; } // 이모지·색 고르기
  return closeOdbPop(); // 인라인 DB 의 떠 있는 칸 — 떼지 않고 칸이 스스로 닫게 한다(닫기 길의 정리가 있다, db/popclose.js)
}

// 안드로이드 뒤로 가기(R0748 폰 2단계, 설계 연동.md §21) — 폰 껍데기가 부른다. true = 여기서 처리함(열린 대화상자·메뉴·링크 카드 닫기 → 옆 서랍 닫기 → 이 칸의 노트 안 뒤로 — Alt+← 와 같다). false 면 껍데기가 앞서 보던 탭으로 간다.
window.__ergoBack = () => {
  if (closeTopDialog()) return true; // 대화상자·팔레트(Esc·바깥 누름과 같이 닫는다, ui.js dialog)
  if (isMenuOpen()) { closeMenu(true); return true; }
  if (closeOverlays()) return true; // 도식 고치기 창·종류 판·필기 칸·떠 있는 칸 — dialog() 로 안 만든 겹창(R0748 결함 찾기 1회차)
  if (closeErgoCard(window)) return true;
  if (shell && shell.matches(".show-side, .show-right")) { closeDrawers(); return true; }
  const t = S.ws && S.ws.tabs[S.ws.active];
  // 갈 곳이 있을 때만 처리한 것으로 센다(없으면 false → 껍데기가 앞 탭으로). 색인에 없는 옛 기록만 남았으면 goHistory 가 안 가므로 처리 안 함
  if (t && t.back && t.back.some((p) => isSpecial(p) || S.index.files.has(p))) { goHistory(-1).catch(() => {}); return true; }
  return false;
};

// 설정 한 틀(R0746 나2 2단계, 설계 연동.md §20): 노트 설정 창의 값을 껍데기 설정 탭 '노트' 갈래에 알리고 받는다. 쓰는 일은 여기서 한다(껍데기는 값을 안 쓴다).
// 준비(ready) 전에는 줄이 없고 값도 안 받는다 — 시작 화면·볼트 읽는 중에 기본값으로 덮어쓰는 길이 없다. 순수 부분은 ui/shellsettings.js(node 시험).
let settingsNotice = null, settingsSeq = 0;
const settingsEnv = () => ({
  phase: ergoCmdState, settings: S.vault ? S.settings : null, lost: !!S.settingsLost, mode: window.__ergoSettingsMode, card: { now: cardNow(), isDefault: loadCard() === null }, raw: rawEditOn(),
  accent: colorAvailable() ? accentState() : null, tplDefault: DEFAULT_TEMPLATE_FOLDER, norm: normPath,
  setCard, setRaw: setRawEditPref, setLive: (on) => { if (S.view && S.view.editor && S.view.editor.setLivePreview) S.view.editor.setLivePreview(on); }, setAccent,
  save: saveSettings, after: () => renderSide(), openGraph: () => openSettingsDialog(), openSync: () => showSide("sync"),
});
window.__ergoSettings = () => ({ ...noteSettings(settingsEnv()), notice: settingsNotice });
window.__ergoSetSetting = async (id, value) => {
  let n = null;
  try { n = await applyNote(settingsEnv(), id, value); } catch (e) { n = { text: String((e && e.message) || e), level: "error" }; }
  if (n) settingsNotice = { ...n, seq: ++settingsSeq };
  window.__ergoSettingsChanged?.();
};

function commandPalette() {
  if (!S.vault) return;
  if (embedded(window) && typeof window.__ergo.report === "function") { window.__ergo.report("palette"); return; }
  palette({
    placeholder: "명령 찾기",
    emptyText: "그런 명령이 없어요.",
    items: (q) => commands().map((c) => ({ ...c, score: q ? fuzzyScore(q, c.label) : 0, sub: c.key })).filter((c) => c.score >= 0).sort((a, b) => b.score - a.score),
    onPick: (it) => it.run(),
  });
}

function pickNote(title) {
  return new Promise((resolve) => {
    let picked = false;
    palette({
      placeholder: title, emptyText: "찾은 노트가 없어요.",
      items: (q) => S.index.suggest(q, 40).map((s) => ({ label: s.name, sub: dirname(s.path), path: s.path, icon: "note" })),
      onPick: (it) => { picked = true; resolve(it.path); },
    });
    const watch = setInterval(() => { if (!isDialogOpen()) { clearInterval(watch); if (!picked) resolve(null); } }, 300);
  });
}

// ---------- 설정 ----------
// 설정 '정보'의 라이선스·제3자 고지 — 앱(exe) 안에 넣어 둔 글을 그대로(R0635, 한 파일 판은 옆에 LICENSE 파일이 없다)
async function showNotices() {
  try {
    const [license, third] = await noteInvoke("app_notices");
    await dialog({ title: "라이선스·제3자 고지", className: "notices", body: h("div", {}, h("div", { class: "msg", text: license }), h("div", { class: "msg", text: third })) });
  } catch (e) { toast("라이선스를 열지 못했어요: " + ((e && e.message) || e), "err"); }
}

// 디자이너 탭 안에서는 설정이 껍데기 설정 탭 한 틀에 모였다 — 설정 단추·명령은 그 탭의 노트 갈래를 여는 문만 남는다. 단독판은 아래 창 그대로.
const inDesigner = () => embedded(window) && typeof window.__ergo?.report === "function";
function openSettings() {
  if (inDesigner()) { window.__ergo.report("settings_open"); return; }
  return openSettingsDialog();
}
async function openSettingsDialog() {
  if (!S.vault) return;
  const full = !inDesigner(); // 디자이너 안에서는 한 틀로 못 옮긴 것(그래프 기본값·정보)만 이 창에 있다
  // 3차 A: 한 화면이라 '새로 연 노트 보기'는 없앰 — 대신 틀 폴더(기본 '틀')
  const tplFolder = h("input", { class: "input set-template-folder", value: S.settings.templateFolder ?? DEFAULT_TEMPLATE_FOLDER, placeholder: DEFAULT_TEMPLATE_FOLDER, "aria-label": "틀 폴더" });
  const folder = h("input", { class: "input", value: S.settings.newNoteFolder || "", placeholder: "비우면 볼트 맨 위" });
  // 켜고 끄기는 스위치 모양 체크 상자(값·키는 그대로)
  const sw = (cls, on, label) => h("input", { type: "checkbox", class: "switch " + cls, role: "switch", checked: on, "aria-label": label });
  const hidden = sw("set-show-hidden", !!S.settings.showHidden, "숨긴 폴더 보이기");
  const live = sw("set-live-preview", S.settings.livePreview !== false, "실시간 미리보기");
  const rawEdit = sw("set-raw-edit", rawEditOn(), "원문 수정");
  const bgSet = cardSettings();
  const graphDef = normalizeGraph(S.settings.graphDefaults); // 그래프 기본값(사본을 고치다 저장 때만 반영)
  folder.setAttribute("aria-label", "새 노트를 만들 폴더");
  let close = () => {};
  const go = (label, fn) => h("button", { type: "button", class: "btn small", on: { click: () => { close(null); fn(); } } }, label);
  const syncText = S.sync ? (S.lastSync ? "켜짐 · 마지막 " + fmtTime(S.lastSync) : "켜짐") : "꺼짐";
  const ME = "이 기기만";
  const allCats = [
    { id: "look", label: "모양", rows: [
      { name: "카드 바탕", desc: "홈 카드 같은 카드 위에 얹는 바탕 진하기. 숫자를 직접 적을 수도 있어요.", scope: ME, block: bgSet.el },
      ...(colorAvailable() ? [{ name: "테마", desc: "화면의 밝기. 고르면 바로 바뀌고 저장 단추와 상관없어요. 인쇄·내보내기는 늘 같은 모양이고, " + (embedded(window) ? "패드·허브와" : "ErgoLauncher 와") + " 같은 값을 따라요.", scope: ME, control: themeSettings().el }] : []),
      ...(colorAvailable() ? [{ name: "대표색", desc: "포인트 색·배경 아이콘·창 아이콘의 색. 고르면 바로 바뀌고 저장 단추와 상관없어요. " + (embedded(window) ? "패드·허브에서도" : "ErgoLauncher 에서도") + " 바꿀 수 있어요.", scope: ME, block: colorSettings().el }] : []),
    ] },
    { id: "editor", label: "편집기", rows: [
      { name: "실시간 미리보기", desc: "커서 없는 줄은 md 기호를 숨겨 꾸며 보여요.", control: live },
      { name: "원문 수정", desc: "켜면 색 속성 {.색}·카드·열 원문도 커서가 가면 보이고 더블클릭으로 고쳐요. 끄면 '원문 고치기' 단추·우클릭으로만.", scope: ME, control: rawEdit },
    ] },
    { id: "files", label: "파일·폴더", rows: [
      { name: "틀 폴더", desc: "새 페이지 틀 목록에 나오는 폴더.", control: tplFolder },
      { name: "새 노트를 만들 폴더", desc: "비우면 볼트 맨 위.", control: folder },
      { name: "숨긴 폴더 보이기", desc: ".odyssey·.trash 를 탐색기에 보여요.", control: hidden },
    ] },
    { id: "sync", label: "동기화", rows: [
      { name: "동기화 " + syncText, desc: embedded(window) ? "연결·자동·노트 스위치는 디자이너 설정에서 해요. 상태와 이 기기의 규칙은 동기화 칸에서 봐요." : "서버 연결과 기기 목록은 동기화 칸에서 다뤄요.", control: go("동기화 칸 열기", () => showSide("sync")) },
    ] },
    { id: "graph", label: "그래프", rows: [
      { name: "그래프 기본값", desc: "그래프 패널 '기본값으로 되돌리기'와 처음 여는 그래프가 쓰는 값. 지금 열린 그래프는 그대로예요.", block: graphForm(graphDef, () => {}, { all: true }) },
    ] },
    { id: "about", label: "정보", rows: [
      { name: "볼트", desc: `${S.meta.name} (${S.meta.kind !== "idb" ? "PC 폴더" : "브라우저 안"}) · 설정 파일 .odyssey/app.json · 배치 .odyssey/workspace.json(이 기기만)` },
      { name: embedded(window) ? "노트 0.1.0" : "ErgoNote 0.1.0", desc: "편집기 CodeMirror 6(MIT) · 바깥 서버로 아무것도 보내지 않아요." },
      globalThis.__TAURI__
        ? { name: "라이선스", desc: "MIT. 라이선스 전문과 제3자 고지는 앱 안에 들어 있어요(설치 폴더·옆 파일 필요 없음).", control: go("전문·제3자 고지 보기", showNotices) }
        : { name: "라이선스", desc: "MIT. 저장소의 LICENSE·THIRD_PARTY_NOTICES.txt 에 라이선스 전문과 제3자 고지가 있어요." },
      { name: "저작권", desc: "© 2026 Moon. 무상 사용 허락, 보증 없음." }, // LICENSE 저작권자 줄과 같이 고친다(R0670)
    ] },
  ];
  const layout = settingsLayout(h, full ? allCats : allCats.filter((c) => c.id === "graph" || c.id === "about"), { start: full ? localStorage.getItem(CAT_KEY) : "graph", store: full ? localStorage : null });
  let saveBtn = null;
  const ok = await dialog({ title: "설정", body: layout.el, className: "settings",
    buttons: [{ label: "취소", value: false }, { label: "저장", kind: "primary", enter: true, value: () => (saveBtn && saveBtn.disabled ? null : true) }],
    onOpen: (box, finish) => {
      close = finish;
      saveBtn = box.querySelector(".dialog-foot .btn.primary");
      // 바뀐 게 없으면 저장 단추를 흐리게(기본값 단추처럼 값만 바꾸는 것도 잡게 누름 뒤에도 본다)
      const all = () => [...box.querySelectorAll(".set-content input, .set-content select")];
      let ctls = all();
      const base = controlState(ctls);
      const upd = () => { ctls = all(); saveBtn.disabled = controlState(ctls) === base; }; // 그래프 무리 줄은 늘고 줄어서 매번 다시 모은다
      for (const ev of ["input", "change"]) box.addEventListener(ev, upd);
      box.addEventListener("click", () => setTimeout(upd, 0));
      upd();
    } });
  if (!ok) { bgSet.revert(); return; }
  { const { panelOpen, ...g } = graphDef; S.settings.graphDefaults = g; } // eslint-disable-line no-unused-vars
  if (full) { // 디자이너 안에서는 나머지 값을 설정 탭 한 틀이 바로 저장한다 — 이 창은 그래프 기본값만 쓴다(열려 있는 동안 바뀐 값을 옛 칸 값으로 덮지 않게)
    bgSet.save();
    S.settings.defaultMode = "source";
    try { S.settings.templateFolder = normPath(tplFolder.value.trim()) || DEFAULT_TEMPLATE_FOLDER; } catch { toast("틀 폴더는 볼트 안 경로여야 해요.", "warn"); }
    S.settings.newNoteFolder = normPath(folder.value.trim()) || "";
    S.settings.showHidden = hidden.checked;
    S.settings.livePreview = live.checked;
    if (rawEdit.checked !== rawEditOn()) setRawEditPref(rawEdit.checked);
    if (S.view && S.view.editor && S.view.editor.setLivePreview) S.view.editor.setLivePreview(live.checked);
  }
  await saveSettings();
  renderSide();
  toast("설정을 저장했어요.", "ok");
}

// ---------- 스냅샷·판 기록 ----------
async function snapshotDialog(path) {
  const snaps = await listSnapshots(S.meta.id, path).catch(() => []);
  const body = h("div", {});
  if (!snaps.length) body.append(h("p", { class: "muted", text: "이 기기에 남은 스냅샷이 없어요. 고치는 동안 5분마다 남기고 7일 동안 둬요." }));
  for (const s of snaps) {
    body.append(h("div", { class: "version-row" }, h("span", { class: "grow num", text: fmtTime(s.time) }), h("span", { class: "small muted", text: `${s.text.length.toLocaleString()}자` }),
      h("button", { type: "button", class: "btn small", on: { click: () => restoreText(path, s.text, "스냅샷 " + fmtTime(s.time)) } }, "보기·되돌리기")));
  }
  dialog({ title: `파일 복구 — ${basename(path)}`, body });
}

async function restoreText(path, text, label, options = {}) {
  const V = options.session || S.v;
  const pre = h("pre", { class: "preview", text });
  const ok = await dialog({ title: label, body: pre, buttons: [{ label: "닫기", value: false }, { label: "이 판으로 되돌리기", kind: "danger", value: true }] });
  if (!ok || V.closed) return false;
  if (options.restore) return (await options.restore()) !== false && !V.closed;
  const cur = S.docs.get(path)?.text ?? await S.vault.readText(path).catch(() => "");
  await addSnapshot(S.meta.id, path, cur, true).catch(() => {});
  await loadDoc(path).catch(() => S.docs.set(path, { text: "", saved: "", dirty: false }));
  onDocChange(path, text);
  await saveDoc(path);
  await reloadDoc(path);
  if (S.view && S.view.path === path) showTab(S.ws.active, true);
  // 동기화가 쓰는 중이면 saveDoc 이 저장을 미뤘다(dirty 가 남음) — 지우지 않고 보류가 풀린 뒤 자동 저장이 쓰게 둔다
  if (S.docs.get(path)?.dirty) toast("되돌릴 글을 화면에 올렸어요. 동기화가 끝나거나 저장되면 파일에 써요. 되돌리기 전 글은 스냅샷으로 남겼어요.", "info", 8000);
  else toast("되돌렸어요. 되돌리기 전 글은 스냅샷으로 남겼어요.", "ok");
  return true;
}

async function serverHistoryDialog(path) {
  if (!S.sync) { toast("동기화를 켜야 서버 판 기록을 볼 수 있어요.", "info"); showSide("sync"); return; }
  const V = S.v, client = S.sync;
  try {
    const h0 = await client.history(path);
    if (V.closed) return;
    const body = h("div", {});
    if (!h0.versions.length) body.append(h("p", { class: "muted", text: "서버에 남은 판이 없어요." }));
    for (const v of h0.versions) {
      body.append(h("div", { class: "version-row" },
        h("span", { class: "grow num", text: fmtTime(v.time || 0) }), h("span", { class: "small muted", text: v.device || "" }), h("span", { class: "small muted", text: `${v.deleted ? "지움" : fmtBytes(v.size || 0)}` }),
        v.deleted ? null : h("button", { type: "button", class: "btn small", disabled: v.restorable === false ? "" : null, on: { click: async () => {
          try {
            if (V.closed || S.syncing) return;
            const bytes = await client.fetchVersion(path, v.version);
            if (V.closed) return;
            const text = syncVersionText(path, bytes);
            if (text !== null) await restoreText(path, text, `서버 판 ${v.version}`, { session: V });
            else {
              await flushAll();
              await V.run(path, async () => {
                if (V.closed) return;
                if (S.syncing) throw new SyncError("동기화가 끝난 뒤 다시 해 주세요.");
                await restoreVersionBytes(V.vault, path, bytes);
              });
              if (V.closed) return;
              await refreshFiles(); await reloadDoc(path); refreshEmbedsOf(path);
              if (S.view?.path === path) showTab(S.ws.active, true);
              scheduleAutoSync(); toast("되돌렸어요. 앞 파일은 휴지통에 남겼어요.", "ok");
            }
          }
          catch (e) { toast("그 판을 받지 못했어요: " + e.message, "err"); }
        } } }, v.restorable === false ? "큰 파일은 아직 되살릴 수 없어요." : syncVersionText(path, new Uint8Array()) === null ? "되돌리기" : "보기·되돌리기")));
    }
    dialog({ title: `서버 판 기록 — ${basename(path)}`, body });
  } catch (e) { toast("판 기록을 받지 못했어요: " + e.message, "err"); }
}

// ---------- 동기화 ----------
function syncLogDialog() {
  const log = S.sync?.log || S.v.syncLog || [];
  const list = h("div", { class: "list" });
  const filter = h("input", { class: "input", placeholder: "경로로 걸러 보기", "aria-label": "동기화 기록 경로" });
  const draw = () => list.replaceChildren(...log.slice().reverse().filter((r) => r.path.includes(filter.value)).map((r) =>
    h("div", { class: "version-row" }, h("span", { class: "num small", text: fmtTime(r.time) }), h("span", { class: "small", text: r.action }),
      h("span", { class: "grow", text: r.path }), h("span", { class: "small muted", text: r.device }))));
  filter.addEventListener("input", draw); draw();
  dialog({ title: "동기화 기록", body: h("div", {}, h("p", { class: "small muted", text: "이번 실행의 기록만 보여요. 앱을 닫으면 사라져요." }), filter, list) });
}

async function deletedFilesDialog() {
  const V = S.v, client = S.sync;
  if (!client?.api.deletedFiles) return;
  try {
    const files = await client.deletedFiles();
    if (V.closed) return;
    const body = h("div", {});
    if (!files.length) body.append(h("p", { class: "muted", text: "지운 파일이 없어요. 지운 뒤 판 보존 기간이 지나면 사라져요." }));
    for (const f of files) {
      const row = h("div", { class: "version-row" }, h("span", { class: "grow", text: f.path }),
        h("span", { class: "num small", text: fmtTime(f.time || 0) }), h("span", { class: "small muted", text: f.device }));
      row.append(h("button", { type: "button", class: "btn small", disabled: !f.version ? "" : null, on: { click: async () => {
        if (V.closed || S.syncing) return;
        try {
          const restore = () => V.run(f.path, async () => {
            if (V.closed) return false;
            if (S.syncing) throw new SyncError("동기화가 끝난 뒤 다시 해 주세요.");
            await client.restoreDeleted(f.path); return true;
          });
          const text = syncVersionText(f.path, new Uint8Array()) === null ? null : syncVersionText(f.path, await client.fetchVersion(f.path, f.version));
          if (V.closed) return;
          if (text === null) await restore();
          else if (!(await restoreText(f.path, text, "지운 파일 — " + basename(f.path), { session: V, restore }))) return;
          if (V.closed) return;
          await refreshFiles(); scheduleAutoSync(); row.remove(); toast("되살렸어요.", "ok");
        } catch (e) { toast(e.message, "err"); }
      } } }, "되살리기"));
      body.append(row);
    }
    dialog({ title: "지운 파일", body });
  } catch (e) { toast("지운 파일을 받지 못했어요: " + e.message, "err"); }
}

async function syncConf(V = S.v) { return (await kvGet("sync", V.key("conf")).catch(() => null)) || null; }
// 서버 등록(deviceKey)이 있는 설정만 동기화에 붙는다 — 옛 Drive 설정(mode 가 서버 등록이 아닌 것)이 남은 볼트는 읽지 않고 안 붙은 것으로 보며, 서버를 새로 등록하면 그 설정이 덮인다
const tauriInvoke = (cmd, args) => hostInvoke(cmd, args); // 단독판 실행 파일 명령 — 노트 플러그인 명령은 noteInvoke(host.js)
const syncReady = (conf) => !!conf && !!conf.deviceKey;
const syncStateKey = (V = S.v) => V.key("state");
// 동기화 상태를 일부러 지울 때(설정 지우기). 세대 번호를 올려, 진행 중이던 동기화가 늦게 끝나도 지운 상태를 다시 저장하지 않게 한다.
// M1(앱 저장소 상태를 통째로 잃으면 지운 파일이 서버 판으로 되살아남)은 일부러 안 고친다: 볼트 폴더 상태 사본은 낡았거나 다른 기기 것일 때 서버 파일을 지울 수 있어(Codex fixc 1차 막힘), 상태를 잃으면 되살아나는 쪽(데이터를 잃지 않는 쪽)이 맞다
async function dropSyncState(V, names) {
  const before = V.syncGen || 0;
  V.syncGen = before + 1;
  try { for (const n of names) await kvDel("sync", V.key(n)); }
  catch (e) { V.syncGen = before; toast("동기화 설정을 못 지웠어요: " + String((e && e.message) || e), "err", 10000); throw e; } // 지우기가 실패했으면 상태가 그대로 있으니 진행 중 동기화의 저장도 계속 허용
}
async function restoreSync() {
  const V = S.v;
  if (designerSyncOn() && await applyDesignerLink()) return; // 디자이너가 이 볼트의 노트 동기화를 맡았다(R0739 4c) — 옛 동기화는 시작하지 않는다
  const conf = await syncConf(V);
  if (!syncReady(conf)) return;
  const keys = await kvGet("keys", V.id).catch(() => null);
  if (keys && !V.closed) await startSync(conf, keys);
}

async function startSync(conf, keys, header = null, area = null) {
  const V = S.v; // 이 시작이 속한 볼트 세션 — 도중에 볼트를 바꿔도 kv 키는 이 세션 id 로만 쓴다(새 볼트 키를 건드리지 않게)
  const api = new SyncApi(conf.server, conf.deviceKey);
  const stateKey = area ? designerStateKey(V) : syncStateKey(V); // 디자이너 동기화(area)는 새 열쇠 이름 — 옛 상태·기준본과 섞이지 않는다(R0739 4c)
  const connection = area ? "designer" : "state"; // 승인 기억도 갈라 둔다(옛 서버 승인이 디자이너 첫 연결 확인을 건너뛰지 않게)
  // 다른 서버·볼트·새 등록으로 다시 연결했으면 이전 연결의 상태·기준본·첫 연결 승인을 버린다 — 이어 쓰면 올리지도 받지도 못하고 같은 경로 항목이 둘 생긴다(결함 찾기 1회차)
  if (area && conf.identity && await dropStaleDesignerState({ get: kvGet, set: kvSet, del: kvDel }, V, conf.identity)) V.syncApproved?.delete(connection);
  const state = await kvGet("sync", stateKey).catch(() => null);
  const gen = V.syncGen || 0;
  if (V.closed) return; // 상태를 읽는 사이 볼트를 바꿨다 — 새 볼트에 옛 볼트 동기화를 달지 않는다
  S.keys = keys;
  const baseKey = (id) => (area ? designerBaseKey(V, id) : V.key("base:" + id)); // 기준본(암호문) — 볼트 밖 앱 저장소, 표식이 맞을 때만 쓰므로 통로가 바뀌어도 그대로
  const client = new SyncClient({ vault: V.vault, api, keys, header, deviceName: conf.deviceName, state: state || undefined, filter: conf.filter, conflict: conf.conflict, auto: conf.auto, area, padSkip: conf.padSkip ?? null, log: V.syncLog ||= [],
    baseStore: { get: (id) => kvGet("sync", baseKey(id)), put: (id, b) => kvSet("sync", baseKey(id), b), del: (id) => kvDel("sync", baseKey(id)) },
    saveState: (st) => ((V.syncGen || 0) === gen ? kvSet("sync", stateKey, st) : undefined), onProgress: (p) => {
      S.syncProgress = p;
      // 파일마다 불린다 — 상태 줄은 250ms 에 한 번만 다시 그린다(입력이 느려지지 않게)
      if (!S.syncPaint) S.syncPaint = setTimeout(() => { S.syncPaint = 0; updateStatus(); }, 250);
    } });
  // 시작 함수는 네트워크를 기다리지 않는다. 실제 첫 맞추기의 파일 쓰기 앞에서 승인한다.
  client.confirmStart = async () => {
    if (V.closed) return false;
    if (V.syncApproved?.has(connection)) return true;
    const ok = await client.confirmConnection(() => V.closed ? false : dialog({ title: "처음 연결", body: h("p", { text: "이 볼트와 원격에 둘 다 파일이 있어요. 연결하면 두 쪽을 합쳐요 — 이름이 같고 내용이 다른 파일은 설정한 충돌 방식대로 처리돼요. 빈 볼트에서 연결하는 쪽이 안전해요." }),
      buttons: [{ label: "취소", value: false }, { label: "합치기", kind: "primary", value: true }] }));
    if ((V.syncGen || 0) !== gen) return false;
    if (!ok) {
      if (S.sync === client) { S.sync = null; clearInterval(S.syncTimer); }
      return false;
    }
    (V.syncApproved ||= new Set()).add(connection);
    return true;
  };
  S.sync = client;
  clearInterval(S.syncTimer);
  // 폰(디자이너 껍데기 `__ergo.phone`, R0739 4e): 배터리 때문에 5분마다·화면이 앞에 있을 때만 — 앞으로 올 때 한 번은 아래 `visibilitychange` 가 맞춘다
  const phone = !!globalThis.__ergo?.phone;
  if (conf.auto !== false) S.syncTimer = setInterval(() => { if (!(phone && document.hidden)) syncNow(true); }, phone ? 300_000 : 60_000);
  if (conf.auto !== false) syncNow(true);
  return true;
}

/**
 * 디자이너가 이 볼트의 노트 동기화를 맡는지 껍데기(`sync_link`)에 묻고 그대로 맞춘다(R0739 4c). 맡으면 true — 그때 이 볼트의 옛 동기화 설정은 `movedToDesigner` 아래로 옮겨 두고(지우지 않는다)
 * 접속 정보로 `area: "note"` 클라이언트를 돌린다. 못 맡으면 false(연결 안 함·노트 스위치 끔·한 볼트 아님·PC 폴더 볼트 아님 — 옛 동기화 그대로). 껍데기가 못 답하면 아무것도 바꾸지 않는다.
 */
async function applyDesignerLink() {
  const V = S.v, meta = S.meta;
  if (!V || V.closed || meta?.kind !== "tauri" || !meta.path) return false; // 디자이너 동기화는 한 볼트(PC 폴더) 하나만 — 브라우저 안 볼트는 올리지 않는다
  const r = await fetchLink(window, meta.path);
  if (V.closed || S.v !== V) return false;
  if (r.error) return !!S.sync?.area; // 못 물었다 — 돌던 디자이너 동기화는 그대로 두고, 없으면 옛 길(옛 설정은 건드리지 않는다)
  S.designerReason = r.link ? null : r.reason;
  if (!r.link) {
    if (S.sync?.area) { clearInterval(S.syncTimer); S.sync = null; S.keys = null; updateStatus(); } // 연결을 끊었거나 노트 스위치를 껐다 — 디자이너 동기화를 멈춘다(옛 설정으로는 자동으로 안 돌아간다 — 동기화 칸의 [옛 노트 동기화로 되돌리기])
    return false;
  }
  const link = r.link;
  // 이미 같은 접속으로 돈다 — 쓰지 않은 열쇠 글자도 비운다. 패드 폴더·패드 스위치가 바뀌었으면 노트가 건너뛸 자리(`pad_skip`)만 바꾼다(다음 맞춤부터, R0739 4d)
  if (S.sync?.area && sameLink(S.sync.designerLink, link)) { link.keys = ""; S.sync.auto = link.auto !== false; S.sync.padSkip = link.pad_skip ?? null; return true; }
  await moveToDesigner({ get: kvGet, set: kvSet }, V); // 옛 deviceKey → movedToDesigner (같은 PC 의 옛 단독판도 옛 서버로 안 올리게)
  const stored = await syncConf(V);
  const keys = await keysFromLink(link); // 꺼낼 수 없는 CryptoKey — link.keys 는 비워진다
  if (V.closed || S.v !== V) return false;
  const marker = { server: link.server, device_key: link.device_key };
  const identity = await connectionIdentity(link, keys);
  if (!(await startSync({ ...designerConf(link, stored), identity }, keys, null, "note"))) return false;
  if (S.sync?.area) S.sync.designerLink = marker;
  return true;
}
/** 껍데기가 연결·노트 스위치가 바뀌었다고 알릴 때(`__ergoSyncLinkChanged`) — 맞추는 중이면 끝난 뒤 */
function relinkSoon(tries = 0) {
  if (!S.vault || S.vault.readOnly) return;
  if (S.syncing && tries < 20) { setTimeout(() => relinkSoon(tries + 1), 1500); return; }
  applyDesignerLink().then(() => { if (S.ws?.side === "sync") renderSync(); updateStatus(); }).catch(() => {});
}
if (designerSyncOn()) window.__ergoSyncLinkChanged = () => relinkSoon();
// 폰 껍데기의 설정 화면(동기화 갈래)이 노트 영역의 상태를 읽는다(R0739 4e 결함 찾기 1회차) — 대량 삭제 멈춤을 토스트를 놓쳐도 다시 찾게. 읽기만 하고 멈춤을 풀지는 않는다(풀기는 아래 동기화 칸의 확인창을 거친다)
if (designerSyncOn()) {
  window.__ergoNoteSyncState = () => ({ on: !!S.sync?.area, massStop: !!S.sync?.massStop, syncing: !!S.syncing, last: S.lastSync || 0 });
  window.__ergoShowSyncPane = () => showSide("sync");
}
/** 멈춤 상태가 바뀌었음을 폰 껍데기에 알린다(데스크톱 노트 탭은 `window.top` 이 자기라 아무 일도 없다) */
function tellShellNoteSync() { try { if (window.top !== window) window.top.__phoneNoteSyncChanged?.(); } catch { /* 껍데기가 아직 없다 */ } }
// 폰: 앱이 다시 앞으로 오면 바로 한 번 맞춘다(자동 맞춤이 켜 있을 때만 — `syncNow(true)` 가 꺼 둔 것·도는 중인 것을 거른다). 데스크톱 노트 탭은 `__ergo.phone` 이 없어 아무것도 안 한다
if (globalThis.__ergo?.phone) document.addEventListener("visibilitychange", () => { if (!document.hidden && S.sync) syncNow(true); });

const scheduleAutoSync = debounce(() => { if (autoSyncEnabled(S.sync)) syncNow(true); }, 10_000);

/** 동기화 받기 훅(SyncClient.onPull) */
function pullHook(V) {
  return (p, bytes, o) => (!V.closed ? reloadDoc(p, { bytes, ...o }) : false);
}
async function syncNow(quiet = false) {
  if (!S.sync) { if (!quiet) { toast("먼저 동기화를 설정해 주세요.", "info"); showSide("sync"); } return; }
  if (S.syncing && S.syncing.vault === S.vault) return;
  if (quiet && S.sync.auto === false) return;
  const vault = S.vault, V = S.v; // 끝나기 전에 볼트를 바꾸면 옛 볼트 결과로 지금 탭·문서·동기화 상태를 건드리지 않는다
  let release, unhold;
  const sync = { vault, done: new Promise((r) => { release = r; }) };
  S.syncing = sync; updateStatus();
  let reloaded = false, hook, started = false;
  const client = S.sync;
  try {
    if (client.confirmStart && !(await client.confirmStart())) return;
    await flushAll(); // 시작 전 입력은 먼저 내려 409 병합 길을 탄다
    unhold = V.hold("sync"); // 이 뒤로 자동 저장·flushAll 은 동기화가 끝나고 reloadDoc 이 합친 뒤에 한다
    // 열린 노트의 받은 판은 디스크에 바로 쓰지 않고 reloadDoc 이 경로 큐 안에서 쓰며 메모리 편집과 합친다
    client.onPull = hook = pullHook(V);
    started = true;
    const r = await client.sync();
    client.massStop = false; client.massToasted = false; // 맞춤이 성공했으니 멈춤 안내·단추를 거두고, 다음에 또 멈추면 다시 알린다
    tellShellNoteSync();
    if (S.vault !== vault) return;
    S.lastSync = Date.now();
    for (const [p, d] of [...S.docs]) if (d.hold && !d.hold.busy && !r.pulled.includes(p) && !r.merged.includes(p)) await reloadDoc(p); // 사본 실패로 멈춘 노트는 이번 동기화에서 다시 시도
    if (S.vault !== vault) return;
    const changed = [...r.pulled, ...r.merged, ...r.removed, ...r.conflicts.map((c) => c.savedAs)];
    if (changed.length) {
      await refreshFiles();
      if (S.vault !== vault) return; // 목록을 읽는 사이 볼트를 바꿨으면 옛 결과를 새 볼트 탭·문서에 쓰지 않는다
      for (const p of [...r.pulled, ...r.merged]) { await reloadDoc(p); refreshEmbedsOf(p); }
      if (S.vault !== vault) return;
      const activePath = S.ws.tabs[S.ws.active]?.path, tabsBefore = S.ws.tabs.length;
      for (const p of r.removed) {
        // 경로 큐 안에서 판단: 진행 중이던 저장이 끝난 뒤, 편집이 있거나 그사이 강제 저장이 파일을 되살렸으면 지우지 않는다
        await S.v.run(p, async () => {
          if (S.vault !== vault) return;
          const d = S.docs.get(p);
          const back = d ? await vault.exists(p) : false; // 기다린 뒤에 dirty 를 본다 — 기다리는 사이 친 입력을 지우지 않게(지우기 직전은 동기 확인)
          if (d?.dirty || back) { toast(`'${basename(p)}' 은(는) 다른 기기에서 지워졌지만 저장하지 않은 편집이 있어 남겨 두었어요. 저장되면 다시 올라가요.`, "warn", 10000); return; }
          if (S.vault === vault && S.ws.tabs.some((t) => t.path === p)) { S.ws.tabs = S.ws.tabs.filter((t) => t.path !== p); S.docs.delete(p); }
        });
        if (S.vault !== vault) return;
      }
      const closed = S.ws.tabs.length !== tabsBefore;
      if (closed) { // 지운 탭의 편집기가 남아 그 뒤 친 글이 버려지지 않게(trashPaths 와 같이 탭을 다시 보인다)
        if (!S.ws.tabs.length) S.ws.tabs = [{ path: NEW_TAB }];
        const i = S.ws.tabs.findIndex((t) => t.path === activePath);
        S.ws.active = i >= 0 ? i : Math.max(0, Math.min(S.ws.active, S.ws.tabs.length - 1));
      }
      renderTabs();
      if (closed) showTab(S.ws.active, true);
    }
    reloaded = true;
    if (r.merged.length) toast(`두 기기의 수정을 합쳤어요: ${r.merged.join(", ")}`, "info", 6000);
    if (r.conflicts.length) toast(`충돌 ${r.conflicts.length}건 — 두 판을 모두 남겼어요: ${r.conflicts.map((c) => c.savedAs).join(", ")}`, "warn", 10000);
    if (r.undecryptable.length) toast(`서버 자료 ${r.undecryptable.length}개를 풀지 못해 건너뛰었어요(다른 암호로 올린 자료일 수 있어요).`, "warn");
    if (r.skipped.length && (!quiet || !S.skipWarned)) { S.skipWarned = true; toast(`20MB 넘는 파일 ${r.skipped.length}개는 동기화하지 않아요(${thisDevice(root)} 에만 있음).`, "info", 8000); }
    if (!quiet) toast(`동기화 끝 — 올림 ${r.pushed.length + r.deletedRemote.length} · 받음 ${r.pulled.length + r.removed.length}`, "ok");
  } catch (e) {
    if (!started) client.logError?.();
    if (S.vault !== vault) return;
    if (e instanceof MassDeleteError) {
      client.massStop = true; // 동기화 칸에 [지운 것이 맞아요 — 올리기] 를 보인다
      tellShellNoteSync();
      if (!client.massToasted) { client.massToasted = true; toast(e.message + " 정말 지운 것이면 동기화 칸의 [지운 것이 맞아요 — 올리기]를 눌러 주세요.", "err", 15000); }
    } else if (e instanceof WrongPasswordError) toast(client.area ? "디자이너 동기화 열쇠가 서버 볼트와 맞지 않아요. 디자이너 설정에서 연결을 끊고 다시 연결해 주세요." : "저장된 키가 서버 볼트와 맞지 않아요. 동기화 판에서 암호를 다시 넣어 주세요.", "err", 10000);
    else if (!quiet || !(e instanceof SyncError && e.status === 0)) toast("동기화하지 못했어요: " + e.message, "err");
    if (e instanceof SyncError && e.status === 401) {
      clearInterval(S.syncTimer);
      S.sync = null;
      toast(client.area ? "이 기기 등록이 해제됐어요. 디자이너 설정에서 다시 연결해 주세요." : "이 기기 등록이 해제됐어요. 다시 등록해 주세요.", "err", 10000);
    }
  } finally {
    // 중간에 실패해도(받기 뒤 상태 저장 실패 등) 이미 디스크에 쓴 받은 판을 열린 문서에 반영한 뒤에야 저장을 푼다
    if (!reloaded && S.vault === vault) for (const p of [...S.docs.keys()]) await reloadDoc(p).catch(() => {});
    if (client.onPull === hook) client.onPull = null;
    if (S.syncing === sync) S.syncing = null;
    unhold?.(); release();
    updateStatus();
    if (S.sync) renderFiles(); // 나무 동기화 표시(올림·충돌)를 새로
    if (S.ws.side === "sync") renderSync();
  }
}

/** 디자이너 안의 동기화 칸(N4, R0739 4c) — 연결·암호·기기·자동·노트 스위치는 디자이너 설정에서 한다. 여기는 상태·지금 동기화·기록·지운 파일·이 기기의 규칙만 */
async function renderDesignerSync(V, conf) {
  const on = !!S.sync?.area;
  const body = h("div", { class: "pane-body" });
  sideEl.replaceChildren(paneHead("동기화", h("span", { class: on ? "badge ok" : "badge warn", text: on ? "✓ 디자이너가 맞춰요" : "꺼짐" })), body);
  body.append(h("p", { class: "small muted", text: "동기화 연결·자동·노트 스위치는 디자이너 설정에서 해요." }));
  if (!on) {
    body.append(h("p", { text: S.designerReason ? reasonText(S.designerReason) : "디자이너에 동기화 상태를 물어보지 못했어요." }));
    if (conf?.movedToDesigner) {
      body.append(h("p", { class: "small muted", text: "이 볼트의 옛 노트 동기화 설정은 디자이너로 옮겨 두었어요(지우지 않았어요). 디자이너 동기화를 쓰지 않으려면 옛 설정으로 되돌릴 수 있어요." }),
        h("button", { type: "button", class: "btn small", on: { click: async () => {
          if (!(await confirmDanger("옛 노트 동기화로 되돌리기", "이 볼트가 옛 서버와 다시 동기화돼요. 디자이너 설정에서 노트 스위치를 켜 두면 다시 디자이너로 옮겨 가요.", "되돌리기"))) return;
          if (await moveBackFromDesigner({ get: kvGet, set: kvSet }, V)) { await restoreSync(); toast("옛 노트 동기화로 되돌렸어요.", "ok"); }
          renderSync();
        } } }, "옛 노트 동기화로 되돌리기"));
    }
    return;
  }
  if (S.sync.massStop) { // 볼트가 한꺼번에 비어 보여 서버 지움을 멈춘 상태 — 정말 지운 것이면 한 번만 풀어 준다
    body.append(h("p", { class: "small", text: "볼트의 노트가 한꺼번에 사라져 동기화를 멈췄어요. 폴더에 잠시 닿지 못하는 것이면 닿게 한 뒤 [지금 동기화] 를 눌러 주세요." }),
      h("button", { type: "button", class: "btn small", on: { click: async () => {
        if (!(await confirmDanger("지운 것이 맞아요 — 올리기", "다른 기기에서도 이 노트들이 지워져요(서버 지운 파일에서 되살릴 수 있어요).", "올리기"))) return;
        S.sync.confirmMassDelete(); S.sync.massStop = false; S.sync.massToasted = false; tellShellNoteSync();
        syncNow();
      } } }, "지운 것이 맞아요 — 올리기"));
  }
  body.append(h("button", { type: "button", class: "btn small", on: { click: syncLogDialog } }, "동기화 기록"));
  if (S.sync.api.deletedFiles) body.append(h("button", { type: "button", class: "btn small", on: { click: deletedFilesDialog } }, "지운 파일"));
  body.append(
    h("div", { class: "stats" },
      h("div", { class: "stat" }, h("div", { class: "small muted", text: "마지막 동기화" }), h("div", { class: "num", text: S.lastSync ? fmtTime(S.lastSync) : "아직" })),
      h("div", { class: "stat" }, h("div", { class: "small muted", text: "이 기기" }), h("div", { text: S.sync.deviceName || "" }))),
    h("button", { type: "button", class: "btn primary", disabled: S.syncing ? "" : null, on: { click: () => syncNow() } }, icon("sync"), S.syncing ? "동기화 중…" : "지금 동기화"),
    h("p", { class: "small muted", text: `서버 ${S.sync.api.base} · ${S.sync.auto === false ? "자동 동기화 꺼짐" : "자동 동기화 켜짐(1분마다·저장 뒤 10초)"}` }));
  syncRulesBlock(V, conf || {}, body);
}

/** 이 기기의 동기화 규칙(받을 종류·제외 폴더·충돌 처리) — 옛 동기화 판과 디자이너 안 판이 같이 쓴다. 저장은 옛 설정 칸(`conf`, IndexedDB)에 하고 접속 열쇠는 거기 쓰지 않는다 */
function syncRulesBlock(V, conf, body) {
  const saveRules = async (patch) => {
    if (S.syncing || V.closed) return;
    Object.assign(conf, patch);
    await kvSet("sync", V.key("conf"), conf);
    if (!V.closed && S.sync) {
      S.sync.filter = conf.filter;
      S.sync.conflict = conf.conflict || "merge";
      S.sync.state.cursor = 0;
      S.sync._fullAt = 0;
      await S.sync.saveState(S.sync.state);
    }
  };
  body.append(h("div", { class: "section-title", text: "이 기기의 동기화 규칙" }));
  for (const [type, label] of Object.entries(FILTER_LABELS)) {
    body.append(h("label", { class: "row small" }, h("input", { type: "checkbox", checked: conf.filter?.types?.[type] !== false, disabled: S.syncing ? "" : null,
      on: { change: (e) => saveRules({ filter: { folders: conf.filter?.folders || [], types: { ...conf.filter?.types, [type]: e.target.checked } } }) } }), label));
  }
  const excluded = h("div", { class: "list" });
  const drawExcluded = () => excluded.replaceChildren(...(conf.filter?.folders || []).map((folder) => h("div", { class: "row small" },
    h("span", { class: "grow", text: folder }), h("button", { type: "button", class: "btn small", disabled: S.syncing ? "" : null,
      on: { click: async () => { await saveRules({ filter: { types: conf.filter?.types || {}, folders: conf.filter.folders.filter((p) => p !== folder) } }); drawExcluded(); } } }, "제외 해제"))));
  drawExcluded();
  const folderInput = h("input", { type: "text", placeholder: "볼트 안 폴더 경로", disabled: S.syncing ? "" : null });
  body.append(h("label", { class: "field" }, h("span", { text: "제외 폴더" }), folderInput), h("button", { type: "button", class: "btn small", disabled: S.syncing ? "" : null,
    on: { click: async () => {
      try {
        const folder = normPath(folderInput.value.trim()).normalize("NFC");
        if (!folder || folder.startsWith("/") || /^[a-z]:/i.test(folder)) throw new Error("볼트 안의 폴더 경로를 넣어 주세요.");
        if (!(S.index.folders || []).some((p) => p.normalize("NFC") === folder)) return toast("볼트에 그 폴더가 없어요. 대소문자까지 같게 넣어 주세요.", "err");
        await saveRules({ filter: { types: conf.filter?.types || {}, folders: [...new Set([...(conf.filter?.folders || []), folder])] } });
        folderInput.value = ""; drawExcluded();
      } catch (e) { toast(e.message, "err"); }
    } } }, "폴더 제외"), excluded,
    h("p", { class: "small muted", text: "끈 종류와 제외한 폴더는 이 기기에서만 맞추지 않습니다. 다른 기기와 원격의 파일은 지워지지 않습니다." }),
    h("label", { class: "field" }, h("span", { text: "충돌 처리" }), h("select", { value: conf.conflict || "merge", disabled: S.syncing ? "" : null,
      on: { change: (e) => saveRules({ conflict: e.target.value }) } },
      h("option", { value: "merge", selected: conf.conflict !== "copy", text: "자동 병합(기본)" }), h("option", { value: "copy", selected: conf.conflict === "copy", text: "충돌 파일 만들기" }))));
}

const FILTER_LABELS = { image: "그림", audio: "오디오", video: "영상", pdf: "PDF", other: "그 밖의 파일" };
async function renderSync() {
  const V = S.v; // 그린 볼트 세션 — 처리기가 기다리는 사이 볼트를 바꿔도 kv 는 이 세션 id 로만 쓰고 새 볼트의 동기화 클라이언트는 건드리지 않는다
  const conf = await syncConf(V);
  if (designerSyncOn() && !syncReady(conf)) return renderDesignerSync(V, conf); // 디자이너 안(N4): 옛 동기화가 안 붙어 있으면 연결·암호·기기 목록 대신 '디자이너 설정에서 해요'(R0739 4c)
  const body = h("div", { class: "pane-body" });
  sideEl.replaceChildren(paneHead("동기화", syncReady(conf) ? h("span", { class: S.sync ? "badge ok" : "badge warn", text: S.sync ? "✓ 켜짐" : "! 암호 필요" }) : null), body);
  body.append(h("button", { type: "button", class: "btn small", on: { click: syncLogDialog } }, "동기화 기록"));
  body.append(h("p", { class: "small muted", text: (phoneUi() ? "내가 돌리는" : "내 PC 에서 돌리는") + " 동기화 서버로만 주고받아요. 노트는 이 기기에서 볼트 암호로 잠근 뒤 보내서, 서버는 내용·이름을 볼 수 없어요." }));
  if (!syncReady(conf)) {
    const server = h("input", { class: "input", value: conf?.server || location.origin, placeholder: "https://내-PC-이름:8765" });
    const name = h("input", { class: "input", value: conf?.deviceName || guessDeviceName(), placeholder: "예: 내 폰" });
    const code = h("input", { class: "input", inputmode: "numeric", placeholder: "서버 창의 6자리 코드", autocomplete: "one-time-code" });
    body.append(
      h("label", { class: "field" }, h("span", { text: "서버 주소" }), server),
      h("label", { class: "field" }, h("span", { text: "이 기기 이름(충돌 사본 이름에 붙어요)" }), name),
      h("label", { class: "field" }, h("span", { text: "기기 등록 코드" }), code),
      h("button", { type: "button", class: "btn primary", on: { click: async () => {
        try {
          const r = await SyncApi.pair(server.value.trim(), code.value.trim(), name.value.trim());
          await kvSet("sync", V.key("conf"), { server: server.value.trim().replace(/\/+$/, ""), deviceKey: r.device_key, deviceId: r.device_id, deviceName: r.name, auto: true });
          toast("이 기기를 등록했어요. 이제 볼트 암호를 넣어 주세요.", "ok");
          renderSync();
        } catch (e) { toast(e.message, "err"); }
      } } }, icon("device"), "기기 등록"),
      h("p", { class: "small muted", text: "코드는 서버 창에 떠요(5분 동안 한 번만 쓸 수 있고, 5번 틀리면 잠겨요). 새 코드는 서버 창에 '코드' 라고 치면 나와요." }));
    return;
  }
  const api = new SyncApi(conf.server, conf.deviceKey);
  if (S.sync?.api.deletedFiles) body.append(h("button", { type: "button", class: "btn small", on: { click: deletedFilesDialog } }, "지운 파일"));
  if (!S.sync) {
    let header = null;
    try { header = await api.getVaultHeader(); }
    catch (e) { body.append(h("p", { class: "badge err", text: "✕ " + e.message })); body.append(forgetButton()); return; }
    const pw = h("input", { class: "input", type: "password", autocomplete: header ? "current-password" : "new-password" });
    const pw2 = h("input", { class: "input", type: "password", autocomplete: "new-password" });
    const remember = h("input", { type: "checkbox", checked: true });
    const bar = h("i");
    const prog = h("div", { class: "progress hidden" }, bar);
    // 폰 판: 첫 받기가 시작되기 전에 이 기기에 받을 종류를 고른다(R0688 — 연결 뒤에는 받는 동안 규칙 체크가 잠겨 고를 틈이 없다). 끈 종류만 conf.filter 에 적어 첫 동기화부터 적용한다
    const firstTypes = phoneUi() ? Object.entries(FILTER_LABELS).map(([type, label]) => {
      const box = h("input", { type: "checkbox", checked: conf.filter?.types?.[type] !== false, "data-type": type });
      return { type, box, row: h("label", { class: "row small" }, box, label) };
    }) : [];
    const go = h("button", { type: "button", class: "btn primary" }, icon("lock"), header ? "볼트 열기" : "볼트 암호 정하기");
    go.addEventListener("click", async () => {
      if (!pw.value) { toast("암호를 넣어 주세요.", "info"); return; }
      if (!header && pw.value !== pw2.value) { toast("두 암호가 달라요.", "warn"); return; }
      if (!header && pw.value.length < 8) { toast("암호는 8자 이상으로 해 주세요.", "warn"); return; }
      go.disabled = true; prog.classList.remove("hidden");
      const onP = (f) => { bar.style.width = Math.round(f * 100) + "%"; };
      try {
        let keys, hd = header;
        if (header) keys = await openVaultHeader(pw.value, header, onP);
        else { const c = await createVaultHeader(pw.value, undefined, onP); await api.initVaultHeader(c.header); keys = c.keys; hd = c.header; }
        pw.value = ""; pw2.value = "";
        if (firstTypes.length) {
          const types = { ...conf.filter?.types };
          for (const t of firstTypes) { if (t.box.checked) delete types[t.type]; else types[t.type] = false; }
          if (JSON.stringify(types) !== JSON.stringify(conf.filter?.types || {})) { conf.filter = { folders: conf.filter?.folders || [], types }; await kvSet("sync", V.key("conf"), conf); }
        }
        if (remember.checked) await kvSet("keys", V.id, keys); else await kvDel("keys", V.id);
        if (V.closed) return; // 암호를 푸는 사이 볼트를 바꿨다 — 새 볼트에 옛 볼트 동기화를 달지 않는다(기억한 키는 옛 볼트 몫에 남겼다)
        if (await startSync(conf, keys, hd)) toast("볼트를 열었어요. 동기화를 시작해요.", "ok");
      } catch (e) {
        toast(e instanceof WrongPasswordError ? "암호가 맞지 않아요. 아무것도 바꾸지 않았어요." : "열지 못했어요: " + e.message, "err");
      } finally { go.disabled = false; prog.classList.add("hidden"); renderSync(); }
    });
    body.append(h("p", { text: header ? "다른 기기에서 정한 볼트 암호를 넣어 주세요." : "이 서버에 처음 올려요. 볼트 암호를 정해 주세요. 잊으면 아무도(서버도) 되살릴 수 없어요." }),
      h("label", { class: "field" }, h("span", { text: "볼트 암호" }), pw),
      ...(header ? [] : [h("label", { class: "field" }, h("span", { text: "한 번 더" }), pw2)]), // null 을 그대로 넘기면 append 가 글자 "null" 을 붙인다
      h("label", { class: "row small" }, remember, "이 기기에서 기억하기(꺼낼 수 없는 키로만 저장, 암호는 저장 안 함)"),
      ...(firstTypes.length ? [h("div", { class: "section-title first-types", text: "이 기기에 받을 것" }),
        h("p", { class: "small muted", text: "노트(.md)는 늘 받아요. 끈 종류는 이 기기에 받지 않고, 서버·다른 기기에는 그대로 있어요. 나중에 동기화 칸에서 바꿀 수 있어요." }),
        ...firstTypes.map((t) => t.row)] : []),
      prog, go, forgetButton());
    return;
  }
  const autoBox = h("input", { type: "checkbox", disabled: S.syncing ? "" : null, checked: conf.auto !== false, on: { change: async (e) => { if (S.syncing) return; conf.auto = e.target.checked; if (S.sync) S.sync.auto = conf.auto; await kvSet("sync", V.key("conf"), conf); if (!V.closed) await startSync(conf, S.keys); } } });
  body.append(
    h("div", { class: "stats" },
      h("div", { class: "stat" }, h("div", { class: "small muted", text: "마지막 동기화" }), h("div", { class: "num", text: S.lastSync ? fmtTime(S.lastSync) : "아직" })),
      h("div", { class: "stat" }, h("div", { class: "small muted", text: "이 기기" }), h("div", { text: conf.deviceName }))),
    h("button", { type: "button", class: "btn primary", disabled: S.syncing ? "" : null, on: { click: () => syncNow() } }, icon("sync"), S.syncing ? "동기화 중…" : "지금 동기화"),
    h("label", { class: "row small" }, autoBox, "자동 동기화", h("span", { class: "muted", text: "켜면 1분마다·저장 뒤 10초, 끄면 지금 동기화만" })),
    h("p", { class: "small muted", text: `서버 ${conf.server}` }));
  syncRulesBlock(V, conf, body);
  body.append(h("div", { class: "section-title", text: "등록된 기기" }));
  const devBox = h("div", { class: "list" }, h("div", { class: "empty", text: "불러오는 중…" }));
  body.append(devBox,
    lockButton(V),
    forgetButton());
  try {
    const d = await api.devices();
    devBox.replaceChildren(...d.devices.map((x) => h("div", { class: "version-row" },
      icon("device"), h("span", { class: "grow" }, h("strong", { text: x.name + (x.id === d.me ? " (이 기기)" : "") }), h("div", { class: "small muted", text: `등록 ${x.created} · 마지막 ${x.last_seen || "-"}` })),
      h("button", { type: "button", class: "btn small danger", on: { click: async () => {
        if (!(await confirmDanger("기기 등록 해제", `'${x.name}' 은(는) 더 이상 이 서버와 동기화할 수 없어요. 그 기기의 노트는 지우지 않아요.`, "해제"))) return;
        try { await api.revokeDevice(x.id); toast("해제했어요.", "ok"); if (x.id === d.me) { await kvDel("sync", V.key("conf")); if (!V.closed) S.sync = null; } renderSync(); }
        catch (e) { toast(e.message, "err"); }
      } } }, "해제"))));
  } catch (e) { devBox.replaceChildren(h("div", { class: "empty", text: "기기 목록을 받지 못했어요: " + e.message })); }
}

function forgetButton() {
  const V = S.v;
  return h("button", { type: "button", class: "btn small", on: { click: async () => {
    if (!(await confirmDanger("동기화 설정 지우기", "이 기기의 서버 주소·기기 키·기억한 볼트 키를 지워요. 노트는 그대로예요.", "지우기"))) return;
    await dropSyncState(V, ["conf", "state"]); await kvDel("keys", V.id);
    if (!V.closed) { clearInterval(S.syncTimer); S.sync = null; S.keys = null; }
    renderSync();
  } } }, "동기화 설정 지우기");
}

function lockButton(V) {
  return h("button", { type: "button", class: "btn small", on: { click: async () => {
    await kvDel("keys", V.id);
    if (!V.closed) { clearInterval(S.syncTimer); S.sync = null; S.keys = null; }
    toast("이 기기에 기억한 키를 지웠어요.", "ok"); renderSync();
  } } }, icon("lock"), "잠그기(기억한 키 지우기)");
}

function guessDeviceName() {
  const ua = navigator.userAgent;
  if (/Android/i.test(ua)) return "안드로이드";
  if (/iPhone|iPad/i.test(ua)) return "아이폰";
  if (/Windows/i.test(ua)) return "윈도 PC";
  if (/Mac/i.test(ua)) return "맥";
  return "내 기기";
}

// ---------- 화면 분할·탭 그룹 고리(web/js/panes/panes.js) — S.view 를 초점 칸 보기로 잇는다, boot 전에 ----------
setPanesHost({
  S, showTab, showTabNow, closeTab, closeOtherTabs, newTab, tabListMenu, toggleRight, inkNew: inkAvailable() ? inkNew : null, flushAll, saveWorkspace, tabLabel, tabMenuExtra, tabIcon,
  setViewHost: (el) => { viewHost = el; },
  afterFocus: () => { renderRight(); updateStatus(); if (S.ws.side === "files") renderFiles(); },
});

// ---------- 3차 A: 페이지 모듈 고리(web/js/pages/host.js) ----------
setPagesHost({
  vault: () => S.vault, // 틀 입히기가 기다리는 사이 볼트 바뀜을 알아보게
  files: () => [...S.index.files.keys()],
  folders: () => S.index.folders || [],
  hidden: (p) => !S.settings.showHidden && HIDDEN_TOP.has(p.split("/")[0]),
  hasFile: (p) => S.index.files.has(p),
  noteText: (p) => S.docs.get(p)?.text ?? S.index.notes.get(p)?.text ?? null,
  readNote: async (p) => { try { return S.docs.get(p)?.text ?? await S.vault.readText(p); } catch { return null; } },
  writeNote: (p, text) => writeNote(p, text),
  settings: () => S.settings,
  favorites: () => S.settings.bookmarks || [],
  isHidden: (p) => userHidden(p), // 홈 목록에서 숨긴 페이지 빼기(사용자 2026-10-25)
  recent: () => S.ws.recent || [],
  mtime: (p) => S.index.files.get(p)?.mtime || 0, // 홈 '최근 바뀐 페이지'
  todayPath: () => S.index.resolve(todayName(), "") || null, // 홈 '오늘 노트'
  coverInfo: (p) => coverInfoOf(p), // 카드 위 칸 = 표지(사용자 2026-10-25)
  coverUrl: (p) => cardCoverUrl(p),
  resolve: (target, from) => S.index.resolve(target, from),
  suggest: (q, n) => S.index.suggest(q, n),
  search: (q, n) => S.index.search(q, n),
  fuzzy: (q, s) => fuzzyScore(q, s),
  commands: () => commands(),
  openFile: (p, opts) => openFile(p, opts || {}),
  fileMenu: (p, x, y, o) => pathMenu(p, x, y, o), // 홈 카드 우클릭(사용자 2026-10-25) — o.cover 면 표지 색 항목도
  openToday: () => openToday(),
  newPage: (folder, name) => (name ? newNote(folder, name) : newNote(folder)),
  finder: () => openFinder(),
  reveal: (folder) => { let acc = ""; for (const part of folder.split("/")) { acc = acc ? acc + "/" + part : part; S.ws.open[acc] = true; } saveWorkspace(); showSide("files"); },
  toast: (msg, kind) => toast(msg, kind),
  orderOf: (dir) => (isManual() ? S.order.folders[dir] || null : null), // 페이지 안 하위 목록도 직접 순서로
});

// ---------- 노트 속성 칸 고리(web/js/props/host.js) ----------
setPropsHost({
  notes: () => S.index.notes,
  tags: () => [...S.index.tagCounts()],
  suggestNotes: (q) => S.index.suggest(q, 12).filter((s) => isNote(s.path)).map((s) => ({ label: s.alias || s.name, detail: dirname(s.path), link: S.index.resolver.linkText(s.path) })),
  readFile: async (p) => ((await S.vault.stat(p).catch(() => null)) ? S.vault.readText(p) : null),
  writeFile: (p, text) => S.vault.writeText(p, text),
  rawMode: () => setMode("raw"),
  openLink: (target, fromPath) => openLink(target, fromPath),
  toast: (m, kind) => toast(m, kind),
  busy: () => isDialogOpen(),
});

// ---------- 3차 B: 블록 위젯 고리(web/js/blocks/host.js) ----------
setBlockHost({
  currentPath: () => (S.view && (S.view.notePath || S.view.path)) || "", // 홈 노트는 .odyssey/home.md
  renderHomeBlock: (box, lang, source) => renderHomeBlock(box, lang, source), // 꾸미는 홈 블록(사용자 2026-10-25)
  // 끼움·그림 한 줄을 읽기 화면과 같은 길(정화된 HTML)로 그린다
  renderInto: async (el, md, fromPath) => {
    const rr = renderMarkdown(md, { resolve: (t) => (t ? S.index.resolve(t, fromPath) : fromPath) });
    el.innerHTML = rr.html; // renderMarkdown 은 정화기를 거친 HTML 만 낸다
    mountWidgets(el, rr, fromPath);
    mountHomeSlots(el, rr); // 열 안 홈 블록
    await hydratePreview(el, fromPath, 0);
    enhancePreview(el, { path: fromPath, text: md });
  },
  pageInfo: (target, fromPath) => {
    const p = S.index.resolve(target, fromPath);
    if (!p) return null;
    const text = S.docs.get(p)?.text ?? S.index.notes.get(p)?.text ?? "";
    const fm = text ? parseFrontmatter(text).data : {};
    return { path: p, title: noteName(p), icon: fm && fm.icon ? String(fm.icon) : "", text }; // text: 페이지 카드 첫 줄(사용자 2026-10-24)
  },
  fileInfo: async (target, fromPath) => {
    const p = S.index.resolve(target, fromPath) || (S.index.files.has(target) ? target : null);
    if (!p) return null;
    const st = await S.vault.stat(p).catch(() => null);
    return { path: p, name: basename(p), size: st ? st.size : 0, sizeText: st ? fmtBytes(st.size) : "" };
  },
  openLink: (target, fromPath, newTab) => openLink(target, fromPath, newTab),
  fileEmbed: (el, href, fromPath) => { const [t, sub = ""] = href.split("#"); const p = S.index.resolve(t, fromPath); return p ? mountFileEmbed(el, p, sub) : false; }, // PDF·재생기·csv 끼움
  // 끼운 블록 그 자리 고치기(사용자 2026-10-24): 원본 노트를 읽고, 고친 글은 평소 저장 길(writeNote)로
  readNote: async (target, fromPath) => { const p = S.index.resolve(target, fromPath); if (!p) return null; return { path: p, text: S.docs.get(p)?.text ?? await S.vault.readText(p) }; },
  writeNote: async (p, text) => { await writeNote(p, text); S.index.setNote(p, text); },
  toast: (m, kind) => toast(m, kind),
});

// ---------- 단축키 ----------
document.addEventListener("keydown", (e) => {
  if (!S.vault || !shell || isDialogOpen()) return;
  const mod = e.ctrlKey || e.metaKey;
  const k = e.key.toLowerCase();
  if (mod && !e.shiftKey && k === "o") { e.preventDefault(); quickSwitcher(); }
  else if (mod && !e.shiftKey && k === "p") { e.preventDefault(); openFinder(); } // 3차 A: 노션식 찾기
  else if (mod && e.shiftKey && k === "p") { e.preventDefault(); commandPalette(); }
  else if (mod && !e.shiftKey && k === "n") { e.preventDefault(); newNote(); }
  else if (mod && !e.shiftKey && k === "e") { e.preventDefault(); const t = S.ws.tabs[S.ws.active]; if (t) setMode(t.mode === "raw" ? "source" : "raw"); } // 3차 A: 원문 보기 켜고 끄기
  else if (mod && !e.shiftKey && k === "w") { e.preventDefault(); if (S.ws.active >= 0) closeTab(S.ws.active); }
  else if (mod && !e.shiftKey && k === "t") { e.preventDefault(); newTab(); }
  else if (e.altKey && !mod && (e.key === "ArrowLeft" || e.key === "ArrowRight")) { e.preventDefault(); goHistory(e.key === "ArrowLeft" ? -1 : 1); }
  else if (e.key === "Escape" && !isImeKeyEvent(e) && shell.matches(".show-side, .show-right")) closeDrawers();
  else if (mod && e.shiftKey && k === "f") { e.preventDefault(); showSide("search"); }
  else if (mod && k === "tab") { e.preventDefault(); paneCycle(e.shiftKey ? -1 : 1); } // 초점 칸 안에서 돈다
});

const trayHooks = {
  flush: () => flushAll({ force: true }),
  dirty: () => [...S.docs.values()].some((d) => d.dirty) || !!workspacePending || !!workspaceWriting,
  sync: () => syncNow(),
  notify: () => dialog({ title: "트레이에서 계속 돌아요", body: h("p", { text: "창을 닫아도 ErgoNote 는 작업 표시줄 오른쪽 트레이에서 계속 돌아요(동기화 포함). 다시 열려면 트레이 아이콘을 누르고, 끝내려면 트레이 메뉴의 '끝내기'를 고르세요." }),
    buttons: [{ label: "알겠어요", kind: "primary", enter: true, value: true }] }),
  warn: () => toast("저장하지 못한 글이나 화면 배치가 있어 끝내지 않았어요. 저장한 뒤 다시 끝내 주세요.", "err", 10000),
};
S.tray = initTray(window, trayHooks);
initShellQuit(window, trayHooks); // ErgoDesigner 탭 안일 때만 — 껍데기 종료가 저장 끝남·저장 안 된 글 있음 신호를 기다린다

const ergoLinks = installErgoLinkQueue(window); // 껍데기가 보내는 `__ergoLink` 를 일찍 세워 둔다(부팅이 끝나기 전에 와도 받는다)
installErgoVault(window, async (path, name) => { // 껍데기 설정이 고른 '한 볼트'를 노트에 연다(R0739) — 대화 없이, 목록에 있으면 그 정보로
  const meta = vaultMetaFor(path, name, (await kvAll("vaults").catch(() => [])).map(([, v]) => v));
  if (await canResumeVault(meta)) await openVault(meta);
});
installErgoSearch(window, S); // 껍데기 `ergo_search`(한 곳에서 찾기)가 묻는 `window.__ergoSearch` — 볼트 색인으로 답한다(R0726 3단계, 단독판에서는 안 세운다)
const ergoCard = (a) => showErgoCard(window, a, { peek: (uri) => window.__ergo.invoke("ergo_peek", { uri }), newValue: applyNewLinkValue, toast,
  sourceLabels: (uri) => (S.view && S.docs.get(S.view.path) ? findLinkLabels(S.docs.get(S.view.path).text, uri) : null) }); // 값 바뀜 비교는 렌더된 글이 아니라 이름표 원문으로
installErgoLinkClicks(window, toast, { card: ergoCard }); // 본문의 `ergo://` 링크 누름(ErgoDesigner 안에서만 건너간다) — 패드·허브 조각은 값 카드를 먼저 띄운다(2단계 N2)
/** 편집기 안 `[이름](ergo://…)` 글자를 눌렀을 때(R0746 가8) — 읽기 화면의 링크 조각과 같은 길(값 카드·ergo_open) */
function followErgoText({ uri, label, rect }) { openErgoUri(window, toast, uri, ergoTextAnchor(uri, label, rect), ergoCard); }
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e) && closeErgoCard(window)) { e.preventDefault(); e.stopPropagation(); } }, true);
document.addEventListener("pointerdown", (e) => { if (window.__ergoCard && !(e.target.closest && (e.target.closest(".ergo-card") || e.target.closest("a.ergo-link")))) closeErgoCard(window); }, true);
boot().then(
  // 시작이 끝난 뒤에 열기 줄을 잇는다 — 처음 볼트를 여는 중에 다른 볼트로 바꾸지 않게(R0672)
  () => startOpenFiles(window, { S, tauriAvailable, kvAll, flushAll, openVault, openFile, refreshFiles, toast, confirm: confirmPlain, isDialogOpen }).catch((e) => toast("노트 파일 열기를 시작하지 못했어요: " + e.message, "err"))
    // 열기 줄이 끝난 뒤에 쌓인 `ergo://` 링크를 처리한다(처음 볼트를 열고 파일을 연 다음 — 볼트가 바뀌는 중에 건너가지 않게, R0726)
    .then(() => ergoLinks?.ready((v) => openErgoLink(v).catch((e) => toast("링크를 열지 못했어요: " + ((e && e.message) || e), "err")))),
  (e) => { appEl.replaceChildren(h("div", { class: "start" }, h("p", { class: "badge err", text: "✕ 시작하지 못했어요: " + e.message }))); });

// 시험·점검용(같은 창 안에서만)
window.__odyssey = { HTML_SCRIPTS, S, enc, updateStatus, renderSync, setMode, openVault, openHome, setHomeEdit, resetHome, setCoverColor, pathMenu, HOME_PATH, // renderSync: 동기화 설정 화면 시험
   refreshFiles, refreshWatched, renderFiles, openFile, movePath, trashPaths, treeUndo, hidePages, setRawEditPref, rightGraph: () => rightGraph }; // movePath~rightGraph: 10-25 숨김 따라가기·그래프·원문 수정 화면 시험용 // setMode·openHome·refreshFiles: 3차 A 화면 시험용, openFile: 읽기·편집 시험
