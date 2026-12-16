// `.md` 파일 열기 요청(R0672, 사용자 2026-11-24 "노트가 MD파일들을 관리하는데 이게 무슨 일이지?").
// 런처가 파일마다 `ergo-note.exe <경로>` 로 띄우면 Rust(open_args.rs)가 경로를 줄에 세우고 이 모듈이 가져가 연다(사용자 답, 질문형 2026-11-24):
//  - 경로가 지금 열린 폴더 볼트 안이면 볼트를 바꾸지 않고 그 노트만 연다(이미 탭이 있으면 그 탭으로).
//  - 아니면 그 파일이 든 폴더를 폴더 볼트로 열고(최근 볼트 목록에 드는 것도 '폴더 열기'와 같다) 그 노트를 연다.
//    알고 있는(최근) 폴더 볼트 가운데 그 파일을 품은 것이 있으면 바로 윗 폴더 대신 그 볼트(가장 깊은 것)를 연다.
//  - 알고 있는 볼트가 품지 않는 **새 폴더**는 열기 전에 한 번 묻는다(사용자 2026-11-24 '새 폴더는 열기 전에 묻기' — 폴더를 통째로 색인하고 .odyssey 설정 폴더가 생기므로).
//    아니오면 아무것도 하지 않는다(폴더 범위 허용도 안 함). 같은 묶음의 같은 새 폴더 파일은 한 번만 묻고, 다른 대화 상자가 떠 있으면 닫힐 때까지 기다린 뒤 묻는다.
//  - 바꾸기 전에 지금 볼트의 저장을 밀어내고, 저장이 안 되면 바꾸지 않는다. 경로가 여러 개면 한 번에 하나씩 차례로.
// 웹(브라우저) 판에서는 경로가 오지 않으므로 아무것도 이어지지 않는다.

import { embedded, hostAvailable } from "../host.js";

const norm = (p) => String(p).replace(/\\/g, "/").replace(/\/+$/, "");
const baseName = (p) => norm(p).split("/").pop() || String(p);

/** `file` 이 `root` 폴더 안이면 그 안의 상대 경로("a/b.md"), 아니면 null. 구분자·대소문자(윈도 볼트)를 가리지 않는다 */
export function relInFolder(root, file) {
  const r = norm(root), f = norm(file);
  return f.toLowerCase().startsWith(r.toLowerCase() + "/") && f.length > r.length + 1 ? f.slice(r.length + 1) : null;
}

/** 파일이 든 바로 윗 폴더(받은 경로의 구분자 그대로). 드라이브 뿌리는 `C:\` 꼴, 유닉스 뿌리는 `/` */
export function folderOf(file) {
  const s = String(file).replace(/[\\/]+$/, "");
  const i = Math.max(s.lastIndexOf("/"), s.lastIndexOf("\\"));
  if (i < 0) return "";
  const dir = s.slice(0, i);
  return dir === "" || /^[A-Za-z]:$/.test(dir) ? dir + s[i] : dir;
}

/** 알고 있는 폴더 볼트 가운데 `file` 을 품은 것 중 가장 깊은 것(없으면 null) */
export function pickVault(known, file) {
  let best = null;
  for (const v of known) {
    if (!v || v.kind !== "tauri" || !v.path || relInFolder(v.path, file) === null) continue;
    if (!best || norm(v.path).length > norm(best.path).length) best = v;
  }
  return best;
}

/** 열기 흐름. deps: {tauri: bool, current() → 지금 볼트 meta|null, known() → 최근 볼트 meta[], whenIdle() → 다른 대화 상자가 없을 때 풀림,
 *  confirm(제목, 글, 확인 단추 글) → bool, flush() → 저장 끝났나(bool), allowFolder(file, folder),
 *  openVault(meta) → false 면 열지 않음, hasNote(rel) → bool, refresh(), openNote(rel), toast(글, 종류)}. 돌려주는 `open(paths)` 는 차례로 끝나면 풀린다 */
export function createOpenFiles(deps) {
  let line = Promise.resolve();

  async function showNote(root, file) {
    const rel = relInFolder(root, file);
    if (!deps.hasNote(rel)) await deps.refresh(); // 방금 바깥에서 만든 파일이 아직 색인에 없을 수 있다
    if (!deps.hasNote(rel)) { deps.toast(`'${baseName(file)}' 은(는) 볼트에서 노트로 보이지 않아요(숨김·제외 폴더 안일 수 있어요).`, "warn"); return; }
    await deps.openNote(rel);
  }

  /** 새 폴더를 볼트로 열어도 되는지 묻는다. 같은 묶음(answers)에서 이미 답한 폴더는 그 답 그대로 */
  async function allowed(folder, answers) {
    const key = norm(folder).toLowerCase();
    if (!answers.has(key)) {
      await deps.whenIdle();
      answers.set(key, await deps.confirm("이 폴더를 볼트로 열까요?", `'${folder}' 폴더 안의 노트를 모두 읽고, 폴더에 .odyssey 설정 폴더가 생겨요.`, "열기"));
    }
    return answers.get(key);
  }

  async function one(file, answers) {
    if (!deps.tauri) { deps.toast("노트 파일 열기는 설치형 앱에서만 돼요.", "warn"); return; }
    const cur = deps.current();
    if (cur && cur.kind === "tauri" && relInFolder(cur.path, file) !== null) { await showNote(cur.path, file); return; } // 볼트를 바꾸지 않는다
    const hit = pickVault(await deps.known(), file);
    const folder = hit ? hit.path : folderOf(file);
    if (!folder) { deps.toast(`'${baseName(file)}' 이(가) 든 폴더를 알 수 없어요.`, "err"); return; }
    if (!hit && !(await allowed(folder, answers))) return; // 아니오 — 저장 밀기·범위 허용·볼트 전환 모두 하지 않는다
    if (cur && !(await deps.flush())) { deps.toast(`저장하지 못한 글이 있어 '${baseName(file)}' 을(를) 열지 않았어요. 저장한 뒤 다시 열어 주세요.`, "warn"); return; }
    await deps.allowFolder(file, folder); // 폴더 고르기 대화를 거치지 않은 폴더 — 이 파일의 윗 폴더만 Rust 가 범위에 더한다
    const meta = hit || { id: "v" + Date.now().toString(36), name: baseName(folder), kind: "tauri", path: folder };
    if ((await deps.openVault(meta)) === false) return; // 저장 못 한 글이 있어 사용자가 바꾸지 않기로 함
    await showNote(meta.path, file);
  }

  return {
    open(paths) {
      const answers = new Map(); // 이 묶음에서 묻은 새 폴더 → 답
      for (const file of paths) {
        line = line.then(() => one(file, answers)).catch((e) => deps.toast(`'${baseName(file)}' 을(를) 열지 못했어요: ${(e && e.message) || e}`, "err"));
      }
      return line;
    },
  };
}

/** 설치형(Tauri)일 때 Rust 의 열기 줄을 잇는다. app: {S, tauriAvailable(), kvAll(스토어), flushAll(), openVault(meta), openFile(path, opts), refreshFiles(), toast, confirm(제목, 글, 확인 글), isDialogOpen()}.
 *  귀를 단 뒤 줄에 쌓인 경로(웹이 준비되기 전에 온 것)를 먼저 가져간다. Tauri 가 아니면 null */
export async function startOpenFiles(w, app) {
  const t = w && w.__TAURI__;
  // 단독판은 자기 명령(`open_files_take`)과 이벤트로, ErgoDesigner 탭(R0714)은 플러그인 명령(`plugin:note|…`)과 껍데기가 부르는 `window.__ergoOpenFiles` 로 잇는다(탭에는 이벤트 권한이 없다)
  const inTab = embedded(w);
  if (!t || !t.core || !(inTab || (hostAvailable(w) && t.event))) return null;
  const cmd = (name) => (inTab ? `plugin:note|${name}` : name);
  const opener = createOpenFiles({
    tauri: app.tauriAvailable(),
    current: () => (app.S.vault ? app.S.meta : null),
    known: async () => (await app.kvAll("vaults").catch(() => [])).map(([, v]) => v),
    whenIdle: () => new Promise((done) => { // 떠 있는 다른 대화 상자 위에 겹쳐 뜨지 않게 닫힐 때까지 기다린다
      const check = () => (app.isDialogOpen() ? setTimeout(check, 300) : done());
      check();
    }),
    confirm: (title, text, ok) => app.confirm(title, text, ok),
    flush: () => app.flushAll(),
    allowFolder: (file, folder) => t.core.invoke(cmd("open_folder_allow"), { file, folder }),
    openVault: (meta) => app.openVault(meta),
    hasNote: (rel) => app.S.index.files.has(rel),
    refresh: () => app.refreshFiles(),
    openNote: (rel) => app.openFile(rel, { newTab: true }),
    toast: app.toast,
  });
  const drain = () => t.core.invoke(cmd("open_files_take")).then((paths) => opener.open(paths)).catch((e) => app.toast("노트 파일 열기 요청을 받지 못했어요: " + ((e && e.message) || e), "err"));
  if (inTab) w.__ergoOpenFiles = drain; // 껍데기가 파일을 줄에 세운 뒤 부른다(`--open <경로>`)
  else await t.event.listen("open-files", drain);
  return drain();
}
