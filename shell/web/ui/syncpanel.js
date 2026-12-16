// 동기화 칸(R0739 4b·4e) — 데스크톱 설정 탭(`tabs/settings.js`)과 폰 설정 화면(`phone-settings.js`)이 한 벌로 쓴다. 칸 id(`sync-…`)는 두 html 이 같게 둔다.
// 규칙·암호·합치기·옛 동기화 끄기는 모두 Rust 쪽(src/sync.rs)이고 여기는 입력과 상태만 그린다. 쓰는 쪽이 `$`(id 로 찾기)·`invoke`·`tell`(알림)·`progress`(진행 글)를 준다.
// phone: 폰 설정 화면(R0739 4e) — 글의 '이 PC'·'패드 폴더'·'허브 단독판' 을 폰에 맞게 바꾼다(폰은 폴더를 고르는 길이 없고 옛 단독판이 없다)
// noteState: 노트 영역(노트 화면이 맞춘다)의 상태를 읽는 함수 `() => {massStop, …} | null` — 노트 영역이 대량 삭제로 멈췄으면 이 갈래에도 보인다(알림을 놓쳐도 찾을 수 있게). openNote: 노트의 동기화 칸을 여는 함수
export function mountSync({ $, invoke, tell, progress, phone = false, noteState = null, openNote = null }) {
  const who = phone ? "이 폰" : "이 PC "; // 뒤에 조사를 바로 붙인다(PC 는 띄어 쓴다)
  // 옛 허브 동기화 끄기 칸 셋(`sync-old`·`sync-old-left`·`sync-old-off`)은 데스크톱 설정 탭에만 있다 — 폰은 옛 허브 동기화가 없어 html 에 두지 않는다(없으면 아무것도 안 하는 칸으로 본다)
  const old = (id) => $(id) || { hidden: true, addEventListener() {} };
  // 동기화(R0739 4b, src/sync.rs) — 규칙·암호·합치기·옛 동기화 끄기는 모두 Rust 쪽이고 여기는 입력과 상태만 그린다(허브 p_sync.js 의 글과 흐름을 옮김).
  // 동기화 암호는 연결하는 순간 열쇠를 만들 때만 쓰고 저장하지 않는다 — 입력칸은 연결 직후 비운다.
  const pad2 = (n) => String(n).padStart(2, "0");
  const stamp = (ms) => { const d = new Date(ms); return `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`; };
  /** 마지막 결과 한 줄(올림·받음·합침·충돌) */
  function lastText(last) {
    if (!last || !last.at) return "아직 맞춘 적이 없습니다";
    if (!last.ok) return `${stamp(last.at)} ${last.halt ? "멈춤" : "실패"} — ${last.error || "알 수 없는 오류"}`;
    const r = last.report || {};
    const parts = [];
    if (r.pushed) parts.push(`올림 ${r.pushed}`);
    if (r.pulled) parts.push(`받음 ${r.pulled}`);
    if (r.deleted_remote || r.deleted_local) parts.push(`삭제 ${(r.deleted_remote || 0) + (r.deleted_local || 0)}`);
    if (r.merged) parts.push(`합침 ${r.merged}`);
    const conflicts = (r.conflicts || []).length;
    if (conflicts) parts.push(`충돌 ${conflicts}(할 일은 '(충돌 …)' 사본, 설정은 ${who}의 동기화 폴더 conflicts 에 파일)`);
    if ((r.skipped || 0) > 0) parts.push(`건너뜀 ${r.skipped}`);
    if ((r.busy || []).length) parts.push(`열린 계산서 ${r.busy.length}개는 닫은 뒤 받아요`);
    if ((r.oversize || []).length) parts.push(`20 MiB 넘는 큰 파일 ${r.oversize.length}개는 올리지 않았어요(${r.oversize.slice(0, 2).map((p) => p.replace(/^pad\/(docs|lib)\//, "")).join(", ")}${r.oversize.length > 2 ? " …" : ""})`);
    const short = (list) => `${list.slice(0, 2).map((p) => p.replace(/^pad\/(docs|lib)\//, "")).join(", ")}${list.length > 2 ? " …" : ""}`;
    if ((r.unsynced || []).length) parts.push(`경로 규칙에 안 맞아 패드 영역이 올리지 못한 계산서 ${r.unsynced.length}개(${short(r.unsynced)}) — 서버에서 지운 것으로 세지 않아요`);
    if ((r.failed || []).length) parts.push(`${who}에서 쓰거나 지우지 못해 건너뛴 파일 ${r.failed.length}개(${short(r.failed.map((f) => f.split(" — ")[0]))}) — 다음 맞춤에서 다시 해 봐요`);
    if ((r.rested || []).length) parts.push(`쉬는 영역: ${r.rested.map((t) => t.replace(/^pad\/(docs|lib)\/ — /, "")).join(" / ")}`);
    return `${stamp(last.at)} 맞춤 — ${parts.length ? parts.join(" · ") : "바뀐 것 없음"}`;
  }
  /** 패드 스위치가 켜 있는데 맞출 폴더를 못 정했거나 닿지 못할 때의 안내 — 그동안 그 갈래는 쉬고(아무것도 올리거나 지우지 않고) 닿으면 이어서 받는다 */
  function padNote(st) {
    const pad = st.pad || {}, a = st.areas || {}, why = [];
    if ((a.pad_docs || a.pad_lib) && pad.hold) why.push(`패드 영역은 쉬고 있어요 — ${pad.hold}`);
    else if (a.pad_docs && !pad.docs) why.push(phone ? "이 폰의 계산서 폴더를 열지 못해 계산서는 쉬고 있어요 — 앱을 다시 켜 보세요." : "패드 폴더가 정해지지 않아 계산서는 쉬고 있어요 — 위 '패드 폴더' 에서 정해 주세요.");
    else if (a.pad_docs && !pad.docs_ok) why.push(`${phone ? "이 폰의 계산서 폴더" : "패드 폴더"}(${pad.docs})에 닿지 못해 계산서는 쉬고 있어요 — 닿으면 이어서 맞춰요(서버의 계산서는 그대로예요).`);
    if (a.pad_lib && !pad.hold && !pad.lib_ok) why.push("패드 앱 자료 폴더에 닿지 못해 표·서식·내 선정기는 쉬고 있어요.");
    const el = $("sync-pad-note");
    el.hidden = !why.length;
    el.textContent = why.join(" ");
  }
  /** 볼트 설정 스위치(R0746 나5)가 켜 있는데 볼트를 못 쓸 때의 안내 — 그동안 그 갈래는 쉬고 볼트 파일을 건드리지 않는다. 깨졌거나 못 읽는 파일은 맞춤 결과의 '읽지 못한 파일'로 따로 나온다 */
  function settingsNote(st) {
    const v = st.settings || {}, a = st.areas || {}, why = [];
    if (a.settings && v.hold) why.push(`볼트 설정은 쉬고 있어요 — ${v.hold}`);
    else if (a.settings && !v.dir) why.push("볼트를 쓰지 않아 볼트 설정은 쉬고 있어요 — 한 볼트를 정하면 이어서 맞춰요.");
    else if (a.settings && !v.ok) why.push(`볼트 폴더에 닿지 못해 볼트 설정은 쉬고 있어요(${v.dir}) — 닿으면 이어서 맞춰요.`);
    const el = $("sync-settings-note");
    el.hidden = !why.length;
    el.textContent = why.join(" ");
  }
  let syncBusy = false;
  function renderSync(st) {
    const on = !!st.configured;
    $("sync-off").hidden = on;
    $("sync-on").hidden = !on;
    old("sync-old").hidden = on || !st.old_sync;
    if (!on) return;
    $("sync-server").textContent = st.url;
    $("sync-device").textContent = st.name;
    $("sync-hub-todo").checked = !!st.areas.hub_todo;
    $("sync-hub-settings").checked = !!st.areas.hub_settings;
    $("sync-note").checked = !!st.areas.note;
    $("sync-pad-docs").checked = !!st.areas.pad_docs;
    $("sync-pad-lib").checked = !!st.areas.pad_lib;
    padNote(st);
    $("sync-settings").checked = !!st.areas.settings;
    settingsNote(st);
    $("sync-auto").checked = !!st.auto;
    old("sync-old-left").hidden = !st.old_sync; // 연결할 때 끄지 못한 옛 연결 — 여기서 다시 끊을 수 있다
    $("sync-last").textContent = "마지막: " + lastText(st.last);
    // 멈춤 안내 — 자료 폴더가 바뀌었거나, 한 갈래의 파일이 한꺼번에 사라졌을 때
    const mass = !!st.last && !st.last.ok && st.last.halt === "mass_delete";
    const halted = st.folder_changed || mass;
    $("sync-halt").hidden = !halted;
    $("sync-confirm").hidden = !(mass && !st.folder_changed);
    if (st.folder_changed) {
      $("sync-halt-text").textContent = "자료 폴더가 바뀌었어요 — 연결할 때의 폴더가 아니라서 아무것도 올리거나 지우거나 받지 않고 멈췄어요.";
      $("sync-halt-hint").textContent = "원래 폴더가 다시 닿으면(저장 위치·드라이브 연결 확인) 저절로 이어집니다. 이 폴더로 계속 쓰려면 [연결 끊기] 뒤 다시 연결해 주세요 — 서버의 자료는 그대로 두고 이 폴더와 맞추며, 그사이 다른 기기에서 고친 할 일은 '(충돌 …)' 사본이 생길 수 있어요.";
    } else if (mass) {
      // 멈춤 글 맨 앞의 갈래 이름(엔진 `mass_group`)으로 가른다 — "허브 설정" 이면 설정 파일, 아니면 자료 폴더 얘기다
      const settingsScope = /허브 설정 \d+개/.test(st.last.error || "");
      const padScope = /(패드 계산서|표 라이브러리|서식|내 선정기) \d+개/.exec(st.last.error || "");
      if (padScope) {
        $("sync-halt-text").textContent = `${who}에서 ${padScope[1]} 파일이 한꺼번에 사라져 동기화를 멈췄어요. 서버와 다른 기기의 자료는 아직 그대로예요.`;
        $("sync-halt-hint").textContent = "폴더가 잠시 안 닿는 것(드라이브 연결·클라우드 동기화 중)이면 닿게 한 뒤 [지금 동기화] 를 누르세요(저절로 이어집니다). 정말 지운 것이면 아래 단추를 한 번 누르세요 — 그 한 번만 다른 기기에서도 지워지고, 지워진 쪽 계산서는 그 기기의 패드 폴더 .trash 로 옮겨져요.";
      } else if (settingsScope) {
        $("sync-halt-text").textContent = `${who}에서 허브 설정 섹션이 한꺼번에 사라져 동기화를 멈췄어요. 서버와 다른 기기의 설정은 아직 그대로예요.`;
        $("sync-halt-hint").textContent = "설정 파일(허브 settings.json)이 잠시 안 읽히거나 비워진 것이면 되돌린 뒤 [지금 동기화] 를 누르세요(저절로 이어집니다). 정말 지운 것이면 아래 단추를 한 번 누르세요 — 그 한 번만 다른 기기의 설정에서도 지워집니다.";
      } else {
        $("sync-halt-text").textContent = `${who}에서 할 일 파일이 한꺼번에 사라져 동기화를 멈췄어요. 서버와 다른 기기의 자료는 아직 그대로예요.`;
        $("sync-halt-hint").textContent = "자료 폴더가 잠시 안 닿는 것이면 닿게 한 뒤 [지금 동기화] 를 누르세요(저절로 이어집니다). 정말 지운 것이면 아래 단추를 한 번 누르세요 — 그 한 번만 다른 기기에서도 지워집니다.";
      }
    }
    noteHalt(st);
  }
  /** 노트 영역이 대량 삭제로 멈췄으면 알린다 — 노트는 노트 화면(웹)이 맞추므로 멈춤 상태도 거기 있다. 알림(토스트)을 놓쳐도 이 갈래에서 다시 찾을 수 있게 한다. 해제 단추는 노트 쪽에 있어 그리로 안내한다 */
  function noteHalt(st) {
    const box = $("sync-note-halt");
    if (!box) return; // 데스크톱 설정 탭에는 없다(노트 탭 안에 동기화 칸이 있다)
    let ns = null;
    try { ns = st.areas && st.areas.note && noteState ? noteState() : null; } catch { /* 노트가 아직 안 떴다 */ }
    const stopped = !!(ns && ns.massStop);
    box.hidden = !stopped;
    if (!stopped) return;
    $("sync-note-halt-text").textContent = `${who}의 노트가 한꺼번에 사라져 노트 동기화를 멈췄어요. 서버와 다른 기기의 노트는 아직 그대로예요.`;
    $("sync-note-halt-hint").textContent = "폴더가 잠시 안 보이는 것이면 앱을 다시 열고 [지금 동기화] 를 눌러 보세요. 정말 지운 것이면 노트의 동기화 칸에서 [지운 것이 맞아요 — 올리기] 를 한 번 누르세요 — 그 한 번만 다른 기기에서도 지워져요.";
  }
  async function refreshSync() {
    // 상태를 못 읽어도(시험 실행·상태 폴더 문제) 설정 탭의 다른 구역과 준비 보고를 막지 않는다 — 까닭만 보인다
    try { renderSync(await invoke("sync_state")); $("sync-err").hidden = true; }
    catch (e) { $("sync-off").hidden = true; $("sync-on").hidden = true; $("sync-err").hidden = false; $("sync-err").textContent = `동기화 상태를 읽지 못했어요 — ${e}`; }
  }
  // 자동 동기화·다른 곳의 동기화가 상태를 바꿨다(껍데기가 부른다) — 입력 중이 아니면 다시 읽는다
  window.__ergoSyncChanged = () => { if (!syncBusy) refreshSync().catch(() => {}); };
  /** 동기화 단추 하나가 도는 동안 단추들을 잠그고 끝나면 상태를 다시 그린다 */
  async function syncRun(what, fn) {
    if (syncBusy) return;
    syncBusy = true;
    // 단추와 스위치 칸 모두 잠근다 — 도는 중에 칸을 바꾸면 `syncBusy` 로 조용히 버려져 화면만 바뀐 채 적용 안 되는 것을 막는다
    const btns = [...document.querySelectorAll("#sync-off button, #sync-on button, #sync-hub-todo, #sync-hub-settings, #sync-note, #sync-pad-docs, #sync-pad-lib, #sync-settings, #sync-auto")];
    btns.forEach((b) => { b.disabled = true; });
    progress(`${what}…`);
    try { await fn(); } catch (e) { tell(String(e), "error"); }
    btns.forEach((b) => { b.disabled = false; });
    syncBusy = false;
    progress("");
    try { await refreshSync(); } catch { /* 설정 탭이 닫히는 중 */ }
  }
  async function syncConnect(mode) {
    const pw = $("sync-pw").value;
    if (mode === "create" && pw !== $("sync-pw2").value) { tell("암호를 두 번 같게 넣어 주세요 — 새 동기화의 암호는 잊으면 되찾을 수 없어요.", "error"); return; }
    await syncRun(mode === "create" ? "새 동기화를 만드는 중" : "연결하는 중", async () => {
      const st = await invoke("sync_connect", { mode, url: $("sync-url").value, code: $("sync-code").value, password: pw, name: $("sync-name").value });
      $("sync-pw").value = ""; $("sync-pw2").value = ""; $("sync-code").value = ""; // 암호·코드는 남기지 않는다
      const old = st.old_sync_result;
      const oldText = old === "off" ? ` ${who}의 옛 허브 동기화는 껐어요(옛 서버 자료는 그대로).` : old && old.failed ? ` 옛 허브 동기화를 끄지 못했어요(${old.failed}) — 아래 [옛 허브 동기화 끊기] 로 다시 끊어 보세요.` : "";
      const bad = st.first_sync_error || (st.last && !st.last.ok ? lastText(st.last) : "");
      tell((bad ? `연결했지만 첫 맞춤이 안 됐어요 — ${bad}` : "연결했습니다 — " + lastText(st.last)) + oldText, bad ? "error" : "ok");
    });
  }
  const openBtn = $("sync-note-open");
  if (openBtn) openBtn.addEventListener("click", () => { try { if (openNote) openNote(); } catch { /* 노트가 아직 안 떴다 */ } });
  $("sync-join").addEventListener("click", () => syncConnect("join"));
  $("sync-create").addEventListener("click", () => syncConnect("create"));
  $("sync-now").addEventListener("click", () => syncRun("맞추는 중", async () => {
    try { await invoke("sync_now"); } catch (e) { tell(String(e), "error"); return; }
    const st = await invoke("sync_state");
    tell(lastText(st.last), st.last && st.last.ok ? "ok" : "error");
  }));
  $("sync-confirm").addEventListener("click", () => syncRun("지운 것을 올리는 중", async () => {
    try { await invoke("sync_confirm_deletes"); } catch (e) { tell(String(e), "error"); }
  }));
  old("sync-old-off").addEventListener("click", () => syncRun("옛 허브 동기화를 끊는 중", async () => {
    try {
      const st = await invoke("sync_old_off");
      const r = st.old_sync_result;
      if (r && r.failed) tell(`옛 허브 동기화를 끊지 못했어요 — ${r.failed}. 잠시 뒤 다시 눌러 주세요(다른 동기화가 도는 중이거나 이 PC 의 설정 파일을 지우지 못한 것일 수 있어요).`, "error");
      else tell(`${who}의 옛 허브 동기화를 껐어요(옛 서버 자료는 그대로).`, "ok");
    } catch (e) { tell(String(e), "error"); }
  }));
  $("sync-disconnect").addEventListener("click", () => syncRun("연결을 끊는 중", async () => {
    await invoke("sync_disconnect");
    tell(`연결을 끊었습니다 — ${who}의 자료는 그대로이고, 서버의 이 기기 등록도 풀었습니다.${phone ? " 다시 맞추려면 등록 코드로 새로 연결해 주세요." : " 허브 단독판의 옛 동기화는 허브 설정에서 다시 연결할 수 있어요."}`, "ok");
  }));
  /** 스위치 하나를 바꾼다 — 새로 켠 갈래는 껍데기가 바로 한 번 맞춰 서버를 처음부터 견준다. 실패하면 체크를 되돌리고 까닭을 보인다 */
  function syncSwitch(id, key, label) {
    $(id).addEventListener("change", () => {
      const box = $(id), on = box.checked;
      syncRun(`${label} ${on ? "켜는" : "끄는"} 중`, async () => {
        try { await invoke("sync_set", { values: { [key]: on } }); tell(`${label}을(를) ${on ? "켰습니다" : "껐습니다"}`, "ok"); }
        catch (e) { box.checked = !on; tell(`${label}을(를) ${on ? "켜" : "끄"}지 못했어요(설정은 그대로예요) — ${e}`, "error"); }
      });
    });
  }
  syncSwitch("sync-hub-todo", "hub_todo", "허브 할 일");
  syncSwitch("sync-hub-settings", "hub_settings", "허브 설정");
  syncSwitch("sync-note", "note", "노트");
  syncSwitch("sync-pad-docs", "pad_docs", "패드 계산서");
  syncSwitch("sync-pad-lib", "pad_lib", "패드 표·서식·내 선정기");
  syncSwitch("sync-settings", "settings", "볼트 설정");
  syncSwitch("sync-auto", "auto", "자동 동기화");
  return { refresh: refreshSync };
}
