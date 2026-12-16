// 노트·패드 탭 시작 스크립트(R0743) — 설정이 볼트 `<볼트>/.ergo/settings/<영역>.json` 에 있게 한다. 껍데기가 볼트를 쓰는 실행에서만 웹뷰를 만들 때 붙인다(`vault_settings::init_script`).
// 두 화면은 설정을 localStorage 에 동기로 읽으므로 화면 코드를 고치지 않고 여기서 (1) 볼트 값으로 localStorage 를 먼저 맞추고 (2) 이 칸들의 setItem·removeItem 을 **바뀐 칸만** 볼트에도 쓴다.
// 원칙(R0743 결함 찾기 2회차): 볼트가 원본이다. 볼트와 이 PC localStorage 를 '통째로' 맞추는 길은 없다 — 첫 옮기기 한 번 말고는 PC → 볼트가 칸별(set/remove)뿐이다.
// cfg: {area:"note"|"pad", keys:[칸…], file:"ok"|"missing"|"broken"|"unreadable", mode:"first"|"sync"|"hold", values:{칸:글}} — file·mode 는 껍데기가 이 웹뷰를 만들 때 본 볼트 파일 상태와 기록(`migrated.json`) 유무로 정한 것.
//  · first — 그 영역 기록이 없다(첫 옮기기): 볼트에 있는 칸은 볼트 값으로 localStorage 를 채우고, 볼트에 없는 칸은 이 PC 값을 볼트로 **한 번** 복사한다(`ergo_settings_import`). 파일이 없거나 깨졌으면 PC 값 전부.
//  · sync  — 기록이 있고 파일을 읽었다: 볼트에 있는 칸은 localStorage 에 채우고, **볼트에 없는 칸은 localStorage 에서도 지운다**(다른 PC 의 '기본값'이 퍼진다). 볼트에 쓰는 일은 바뀐 칸뿐.
//  · hold  — 기록은 있는데 파일이 없거나(동기화 폴더가 아직 안 내려받음 등)·깨졌거나·못 읽었다: 이번 실행은 이 영역을 건드리지 않는다. localStorage 그대로, 볼트에 쓰지 않고, 바뀐 칸만 대기 목록에 쌓는다.
// 대기 목록(localStorage `__ergoSettingsPending:<영역>` = JSON {칸: 값|null}, null = 지움) — 볼트에 못 보낸 칸만 남는다. 다음 시작(first·sync)에 **그 칸만** 다시 보내고(다른 칸은 건드리지 않음) 보내는 동안 볼트 값보다 대기 값이 먼저다.
// '바뀐 칸' = 값이 실제로 달라진 칸 — 같은 값 setItem·없는 칸 removeItem 은 보내지도 대기에 쌓지도 않는다(설정창 [저장] 이 안 건드린 칸도 다시 쓰므로, 켜 둔 PC 의 옛 값이 다른 PC 의 새 값을 덮지 않게).
// 같은 탭이 다시 불러올 때(새로고침)는 sessionStorage 표식으로 채우기를 건너뛴다 — 그동안 쓴 값은 이미 localStorage 와 볼트에 같이 있다(대기 칸 다시 보내기는 한다).
(function () {
  let cfg = __ERGO_SETTINGS__;
  // 폰(R0739 4e): 앱이 한 웹뷰 안 iframe 이라 같은 스크립트를 모든 프레임에 붙이고 `{frames:{note:cfg, pad:cfg}}` 를 준다 — 프레임 경로(`/note/`·`/pad/`)가 맞는 iframe 만 그 영역으로 돈다(껍데기·찾기·설정·허브 화면은 건드리지 않는다)
  const framed = !!cfg && !!cfg.frames;
  // 폰: 앱을 켤 때 한 번 만든 이 스크립트가 같은 프로세스 안에서 웹뷰가 새로 만들어질 때(글자 크기·화면 크기 바뀜으로 액티비티가 다시 만들어짐 — wry 가 저장해 둔 시작 스크립트를 다시 씀)에도 다시 돈다.
  // 그때 켤 때의 값을 다시 채우면 그동안 바꾼 칸이 되돌아간다 → 이 켜짐의 표식(`nonce`)을 localStorage 에 남겨 같은 표식이면 채우기를 건너뛴다(앱을 새로 켜면 표식이 달라져 볼트 값을 다시 채운다)
  const nonce = framed && typeof cfg.nonce === "string" ? cfg.nonce : "";
  if (framed) {
    const m = /^\/(note|pad)\//.exec(location.pathname);
    cfg = m && window.top !== window ? cfg.frames[m[1]] : null;
  }
  try {
    if (!cfg || (!framed && window.top !== window) || !window.__ergo || typeof window.__ergo.invoke !== "function") return;
    const ls = window.localStorage;
    const P = Object.getPrototypeOf(ls);
    const set = P.setItem, remove = P.removeItem;
    const keys = new Set(cfg.keys);
    const mode = cfg.mode === "sync" || cfg.mode === "first" ? cfg.mode : "hold"; // 모르는 갈래는 건드리지 않는 쪽
    window.__ergoSettingsMode = mode; // 앱이 읽는 표지(R0746 나2 2단계) — 설정 탭 줄이 보류(hold)면 칸을 끄고 까닭을 보이게. 값은 안 바뀐다
    const pendingKey = "__ergoSettingsPending:" + cfg.area;
    let chain = Promise.resolve();
    // 호출은 한 줄로 이어 보낸다 — 첫 옮기기가 끝난 뒤에 칸 쓰기가 가야 볼트 파일이 칸 하나만 든 채 만들어지지 않는다
    const send = (cmd, args) => { const p = chain.then(() => window.__ergo.invoke(cmd, args)); chain = p.catch(() => {}); return p; };
    // 대기 목록 — 못 읽거나 모양이 틀리면 빈 목록(칸 이름이 아닌 것·글도 null 도 아닌 값은 버린다)
    const readPending = () => {
      const o = {};
      try {
        const raw = JSON.parse(ls.getItem(pendingKey));
        if (raw && typeof raw === "object" && !Array.isArray(raw)) for (const k of Object.keys(raw)) if (keys.has(k) && (raw[k] === null || typeof raw[k] === "string")) o[k] = raw[k];
      } catch { /* 없거나 깨졌으면 빈 목록 */ }
      return o;
    };
    const writePending = (o) => { try { if (Object.keys(o).length) set.call(ls, pendingKey, JSON.stringify(o)); else remove.call(ls, pendingKey); } catch { /* 목록을 못 써도 화면은 그대로 */ } };
    const addPending = (k, v) => { const o = readPending(); o[k] = v; writePending(o); };
    const dropPending = (k, only) => { const o = readPending(); if (k in o && (only === undefined || o[k] === only)) { delete o[k]; writePending(o); } };
    const mark = "__ergoSettings:" + cfg.area;
    let done = false;
    try { done = window.sessionStorage.getItem(mark) === "1"; } catch { /* 표식을 못 읽으면 다시 채운다 */ }
    const startKey = "__ergoSettingsStart:" + cfg.area;
    if (!done && nonce) { try { done = ls.getItem(startKey) === nonce; } catch { /* 못 읽으면 다시 채운다 */ } } // 같은 켜짐에서 웹뷰만 새로 만들어졌다 — 이미 채웠고 그 뒤 바뀐 칸은 볼트와 같이 있다
    const has = (k) => Object.prototype.hasOwnProperty.call(cfg.values || {}, k);
    // 칸 하나를 볼트로 — 성공하면 그 칸의 대기를 지우고(그 칸이 아직 같은 대기 값일 때만: only), 실패하면 그 칸만 대기 목록에 둔다
    const push = (k, v, only) => send("ergo_settings_set", { area: cfg.area, key: k, value: v }).then(() => dropPending(k, only), () => { if (only === undefined) addPending(k, v); });
    if (mode === "first" || mode === "sync") {
      const pend = readPending();
      if (!done) {
        const rest = {};
        for (const k of cfg.keys) {
          if (k in pend) continue; // 이 PC 에서 아직 못 보낸 칸 — 대기 값(= localStorage 값)이 먼저
          if (has(k)) set.call(ls, k, String(cfg.values[k]));
          else if (mode === "sync") remove.call(ls, k); // 볼트에 없는 칸 — 다른 PC 가 기본값으로 돌렸다
          else { const v = ls.getItem(k); if (v !== null) rest[k] = v; } // 첫 옮기기: 볼트에 없는 칸은 이 PC 값을 볼트로
        }
        if (Object.keys(rest).length) {
          // 첫 복사가 실패하면 그 칸만 대기 목록에 둔다 — 다음 시작에 칸별로 다시 보낸다(그 사이 칸 쓰기가 파일을 먼저 만들어도 이 칸들은 지워지지 않는다)
          send("ergo_settings_import", { area: cfg.area, values: rest }).catch(() => { for (const k of Object.keys(rest)) addPending(k, rest[k]); });
        }
      }
      for (const k of Object.keys(pend)) push(k, pend[k], pend[k]); // 앞서 못 보낸 칸만 다시
    }
    try { window.sessionStorage.setItem(mark, "1"); } catch { /* 표식을 못 써도 다음에 다시 채울 뿐 */ }
    if (nonce) { try { set.call(ls, startKey, nonce); } catch { /* 표식을 못 써도 웹뷰가 다시 만들어질 때 다시 채울 뿐 */ } }
    // 칸 쓰기를 볼트에도(바뀐 칸만) — 채우기 뒤에 걸어 채우기 자체는 되돌아 쓰지 않는다. hold 에서는 보내지 않고 대기 목록에만 쌓는다
    const sent = (k, v) => { if (mode === "hold") addPending(k, v); else push(k, v); };
    // 값이 안 바뀐 setItem·없는 칸의 removeItem 은 '바뀐 칸'이 아니다 — 보내지 않는다(설정창 [저장] 은 안 건드린 칸도 다시 쓴다: 켜 둔 PC 의 옛 값이 다른 PC 의 새 값을 덮지 않게, 3회차 1번)
    P.setItem = function (k, v) {
      const key = String(k), val = String(v), mine = this === ls && keys.has(key);
      const same = mine && ls.getItem(key) === val;
      set.call(this, k, v);
      if (mine && !same) sent(key, val);
    };
    P.removeItem = function (k) {
      const key = String(k);
      const had = this === ls && keys.has(key) && ls.getItem(key) !== null;
      remove.call(this, k);
      if (had) sent(key, null);
    };
  } catch { /* 설정을 볼트에 못 두어도 화면은 옛 자리 값으로 그대로 뜬다 */ }
})();
