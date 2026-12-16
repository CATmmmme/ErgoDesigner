// include 영역(P2-X12b): 다른 .odpad 의 정의(defs)나 값(values)을 끌어온다. 참고처: Fluent 2 (PC 프로그램 — 입력 칸과 상태 줄).
// 보안의 본체는 Rust(pad-app registry.rs)다 — 문서 폴더 밖 경로·링크·순환·신뢰 안 된 문서는 거기서 거절한다. 여기 checkPath 는 같은 글자 규칙(pad-core regions/include.rs check_path)을 입력 칸에서 먼저 알려 주는 거울이다(바꾸면 양쪽을 함께).
// 신뢰하지 않은 문서의 include 는 Rust 가 종류를 untrusted_code 로 바꿔 보내므로 이 정의가 그려지지 않는다(trust.js 가 '이 문서 신뢰' 단추).
// 저장: path(문서 폴더 기준 상대, 구분 /), mode(defs|values), cached_at(글 또는 {at, values}). op: {op:"kind", kind:"include", region, spec}.
// 화면 연결 계약: row.edit(op) → Promise<boolean>(C2), row.call(name, args) → Promise<json> (doc_kind: load{region}·refresh{region}, 응답 status ok|error|no_cache),
//   열기는 connect({open(row) → Promise}) 로 호스트가 건다(Docs::include_open — 새 탭). 연결이 없으면 해당 단추를 막고 안내한다.
// 외부 참조(W7-11): xref = {watch, cache{at, hash}} — '원본이 바뀌면 자동 갱신' 체크가 watch 를 바꾼다(다른 키는 남김). 호스트가 이벤트 xref-changed 를 받아 def.xref(row, change) 를 부르면
//   새로고침과 같은 길(call "refresh" + {auto:true})로 읽고, 응답이 unchanged 면 편집을 만들지 않는다. 그리기 전에 온 알림은 connect({open, pending(row) → change|null}) 로 가져간다.
//   원본 이름 단추를 누르면 이름을 클립보드에 넣는다.
(function (root) {
  "use strict";
  let host = null;
  const states = new WeakMap();
  const isObj = (x) => x && typeof x === "object" && !Array.isArray(x);
  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  // Windows 예약 장치 이름 — COM·LPT 뒤 ASCII 1~9 와 위첨자 ¹²³ 모두(Microsoft 'Naming Files, Paths, and Namespaces').
  const DEVICE = /^(con|prn|aux|nul|conin\$|conout\$|(com|lpt)[1-9¹²³])$/i;
  // Rust `str::trim`·`trim_end` 와 같은 공백 집합(유니코드 White_Space). JS 의 trim 은 U+FEFF 까지 떼므로 쓰지 않는다 — core check_path 와 같아야 한다.
  const WS = "\\t-\\r \\u0085\\u00a0\\u1680\\u2000-\\u200a\\u2028\\u2029\\u202f\\u205f\\u3000";
  const trimAll = (s) => s.replace(new RegExp(`^[${WS}]+|[${WS}]+$`, "g"), "");
  const trimEnd = (s) => s.replace(new RegExp(`[${WS}]+$`), "");
  // 문서 폴더 아래 상대 경로인가 — 거절 이유 글(통과면 null). 규칙은 core check_path 와 같다.
  function checkPath(path) {
    if (typeof path !== "string" || !trimAll(path)) return "경로가 비었습니다";
    if ([...path].length > 260) return "경로가 너무 깁니다";
    if (/[\u0000-\u001f\u007f-\u009f]/.test(path)) return "제어 문자가 들어 있습니다";
    if (path.includes(":")) return "드라이브 문자·대체 데이터 스트림(쌍점)은 쓸 수 없습니다";
    if (path.includes("\\")) return "역슬래시는 쓸 수 없습니다 — 구분은 / 하나입니다";
    if (path.startsWith("/")) return "절대 경로는 쓸 수 없습니다";
    for (const part of path.split("/")) {
      if (part === "") return "빈 마디가 있습니다";
      if (part === ".") return "'.' 마디가 있습니다";
      if (part === "..") return "문서 폴더 밖(상위 폴더)으로 나갈 수 없습니다";
      if (part.endsWith(".") || part.endsWith(" ")) return "끝이 점·공백인 이름이 있습니다";
      if (DEVICE.test(trimEnd(part.split(".")[0]))) return "장치 이름이 있습니다";
    }
    return /\.odpad$/i.test(path) ? null : "지금은 .odpad 문서만 가져옵니다";
  }
  const cachedAt = (c) => (typeof c === "string" ? c : isObj(c) && typeof c.at === "string" ? c.at : "");
  // 새 저장 본문: path·mode 를 갈아 끼우고 나머지는 그대로. 경로나 방식이 바뀌면 옛 저장값(cached_at)은 그 원본의 것이 아니므로 지운다(깨진 저장값도 이 길로 복구된다).
  // 외부 참조의 지문 캐시(xref.cache)도 같이 지운다 — 남기면 자동 갱신이 '지문 같음'으로 저장값을 다시 만들지 않는다. xref 의 다른 키(watch·모르는 키)는 남긴다.
  function build(base, path, mode) {
    if (mode !== "defs" && mode !== "values") throw Error("가져오기 방식은 defs·values 만 쓸 수 있습니다");
    const why = checkPath(path);
    if (why) throw Error(why);
    const { cached_at: _old, ...rest } = base;
    if (base.path === path && base.mode === mode) return { ...base, path, mode };
    if (isObj(rest.xref)) { const { cache: _cache, ...xref } = rest.xref; rest.xref = xref; }
    return { ...rest, path, mode };
  }
  // 정의 줄 → 이 문서에서 쓰는 이름("f(x) := …" → "f", "L := …" → "L"). 정의가 아닌 줄은 null.
  const nameOfLine = (line) => {
    const at = typeof line === "string" ? line.indexOf(":=") : -1;
    return at > 0 ? line.slice(0, at).replace(/\(.*$/s, "").trim() || null : null;
  };
  // 응답이 보여 주는 원본 이름(중복 없이, 나온 순서).
  const namesOf = (reply) => {
    if (!isObj(reply) || reply.status !== "ok") return [];
    const all = reply.mode === "values" ? (reply.values || []).map((v) => v?.name) : (reply.lines || []).map(nameOfLine);
    return [...new Set(all.filter((n) => typeof n === "string" && n))];
  };
  const MAX_NAMES = 100;
  // 응답 → 상태 글과 경고 여부.
  function describe(reply) {
    if (!isObj(reply)) return ["응답 없음", true];
    if (reply.status === "error") return [reply.message || "읽지 못했습니다", true];
    if (reply.status === "no_cache") return [reply.message || "저장값이 없습니다 — 새로고침하세요", false];
    if (reply.status !== "ok") return [`알 수 없는 응답 ${reply.status}`, true];
    if (reply.unchanged) return ["원본 내용이 지난번과 같습니다 — 바꾸지 않았습니다", false];
    const at = reply.cached_at ? ` (${reply.cached_at})` : "";
    const skipped = Array.isArray(reply.skipped) && reply.skipped.length ? ` · 담지 못한 이름: ${reply.skipped.join(", ")}` : "";
    if (reply.mode === "values") return [`저장값 ${(reply.values || []).length}개${at}${skipped}`, false];
    return [`정의 ${(reply.lines || []).length}줄을 가져왔습니다${at}`, false];
  }
  const status = (s, text, alert) => { s.status.textContent = text; s.status.setAttribute("role", alert ? "alert" : "status"); };

  function paint(s) {
    const spec = isObj(s.row.view.spec) ? s.row.view.spec : {};
    s.path.value = typeof spec.path === "string" ? spec.path : "";
    s.mode.value = spec.mode === "values" ? "values" : "defs";
    const idle = s.busy;
    s.refresh.disabled = idle || typeof s.row.call !== "function";
    s.open.disabled = idle || !host;
    s.open.hidden = /\.odpad$/i.test(s.path.value.trim()); // 옛 계산서(.odpad)는 열지 않는다 — 판 5단계(14절). 단추를 숨기고 읽어 오기·이름 목록은 그대로
    s.apply.disabled = idle || typeof s.row.edit !== "function";
    s.watch.checked = isObj(spec.xref) ? spec.xref.watch === true : false;
    s.watch.disabled = idle || typeof s.row.edit !== "function" || typeof s.row.call !== "function";
  }
  // 원본 이름 목록: 이름을 누르면 이 문서에서 쓰는 참조 글(이름)을 클립보드에 넣는다.
  function paintNames(s, reply) {
    if (!isObj(reply) || reply.status === "error" || reply.unchanged) return; // 읽기 실패·내용 같음 응답은 이름을 싣지 않는다 — 있던 목록을 지킨다
    const names = namesOf(reply);
    const buttons = names.slice(0, MAX_NAMES).map((name) => {
      const b = el(s.doc, "button", name); b.type = "button";
      b.setAttribute("title", "누르면 이름을 복사합니다"); b.setAttribute("aria-label", `${name} 이름 복사`);
      b.addEventListener("click", () => copyName(s, name));
      return b;
    });
    if (names.length > MAX_NAMES) buttons.push(el(s.doc, "span", ` … 외 ${names.length - MAX_NAMES}개`));
    s.names.replaceChildren(...buttons);
  }
  async function copyName(s, name) {
    try {
      const clip = root.navigator?.clipboard;
      if (!clip?.writeText) throw Error("클립보드를 쓸 수 없습니다");
      await clip.writeText(name);
      status(s, `'${name}' 이름을 복사했습니다`, false);
    } catch (e) { status(s, String(e.message || e), true); }
  }
  const specKey = (s) => JSON.stringify(s.row.view.spec ?? null);
  // 요청을 보낼 때의 spec 을 기억하고, 응답이 왔을 때 spec 이 달라졌으면 그 응답은 버린다(낡은 응답이 더 새 설정을 덮어쓰지 않게).
  // 읽는 중(busy)에 들어온 update 는 잃지 않는다 — `again` 에 적어 두었다가 끝나면 지금 설정으로 다시 읽는다.
  // auto: 원본 감시(xref.watch)가 부른 새로고침 — 내용이 지난번과 같으면 Rust 가 새 본문을 주지 않아(`unchanged`) 편집을 만들지 않는다.
  async function show(s, name, auto = false) {
    if (typeof s.row.call !== "function") return status(s, "include 읽기 연결 전 — 설정은 보존됩니다", false);
    const sent = specKey(s);
    s.busy = true; s.again = false; paint(s);
    let saved = false;
    try {
      const reply = await s.row.call(name, auto ? { region: s.row.view.id, auto: true } : { region: s.row.view.id });
      if (specKey(s) !== sent) { s.again = true; return; }
      const [text, alert] = describe(reply);
      if (name === "refresh" && reply?.status === "ok" && isObj(reply.spec)) {
        if ((await s.row.edit({ op: "kind", kind: "include", region: s.row.view.id, spec: reply.spec })) !== true) throw Error("저장하지 못했습니다. 다시 새로고침하세요");
        saved = true; // 이 저장이 부른 update 는 다시 읽지 않는다(상태 줄의 '담지 못한 이름'을 지우지 않게)
      }
      paintNames(s, reply);
      status(s, text, alert);
    } catch (e) { status(s, String(e.message || e), true); }
    finally {
      s.busy = false; paint(s);
      if (s.again && !saved) { s.again = false; void show(s, "load"); }
      else if (s.watched) { s.watched = false; void watched(s); }
    }
  }
  const isWatching = (s) => isObj(s.row.view.spec) && isObj(s.row.view.spec.xref) && s.row.view.spec.xref.watch === true;
  // 원본이 바뀌었다는 알림(이벤트 xref-changed)을 받았다: 읽는 중이면 끝난 뒤 한 번, 아니면 바로 기존 새로고침 길(자동 표지)로 읽는다. 그 사이 감시를 껐으면 무시.
  async function watched(s) {
    if (!isWatching(s)) return;
    if (s.busy) { s.watched = true; return; }
    await show(s, "refresh", true);
  }
  // 호스트(app.js)가 부른다: change = {state: "changed"|"error", message?}. 이 영역이 처리했으면 true.
  function xref(row, change) {
    const s = states.get(row);
    if (!s) return false;
    if (change?.state === "error") status(s, change.message || "원본을 읽을 수 없습니다", true);
    else void watched(s);
    return true;
  }
  // 켜고 끄기: xref.watch 만 바꾼 본문을 편집 하나로 저장한다(xref 의 다른 키는 남긴다). 켜면 한 번 읽어 지문 기준을 만든다.
  async function setWatch(s) {
    const on = s.watch.checked;
    try {
      if (typeof s.row.edit !== "function") throw Error("이 화면에서는 아직 저장할 수 없습니다");
      const spec = isObj(s.row.view.spec) ? s.row.view.spec : {};
      s.busy = true; paint(s);
      const ok = (await s.row.edit({ op: "kind", kind: "include", region: s.row.view.id, spec: { ...spec, xref: { ...(isObj(spec.xref) ? spec.xref : {}), watch: on } } })) === true;
      s.busy = false;
      if (!ok) throw Error("저장하지 못했습니다. 다시 눌러 주세요");
      paint(s);
      if (on) await show(s, "refresh", true);
      else status(s, "자동 갱신을 껐습니다", false);
    } catch (e) { s.busy = false; paint(s); status(s, String(e.message || e), true); }
  }
  async function apply(s) {
    try {
      const spec = build(isObj(s.row.view.spec) ? s.row.view.spec : {}, s.path.value, s.mode.value);
      if (typeof s.row.edit !== "function") throw Error("이 화면에서는 아직 저장할 수 없습니다");
      s.busy = true; paint(s);
      if ((await s.row.edit({ op: "kind", kind: "include", region: s.row.view.id, spec })) !== true) throw Error("저장하지 못했습니다. 다시 저장하세요");
      s.busy = false;
      await show(s, "load");
    } catch (e) { s.busy = false; paint(s); status(s, String(e.message || e), true); }
  }
  async function open(s) {
    if (!host) return status(s, "문서 열기 연결 전입니다", false);
    s.busy = true; paint(s);
    try { await host.open(s.row); } catch (e) { status(s, String(e.message || e), true); }
    finally { s.busy = false; paint(s); }
  }
  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 include op 를 보내지 않는다.
    const s = { row, doc, busy: false };
    const field = (label, input) => { const w = el(doc, "label"); w.append(el(doc, "span", `${label} `), input); return w; };
    s.path = el(doc, "input"); s.path.type = "text";
    s.path.setAttribute("aria-label", "가져올 문서 경로(문서 폴더 기준)");
    s.path.setAttribute("placeholder", "예: 공통/재료.odpad");
    s.mode = el(doc, "select"); s.mode.setAttribute("aria-label", "가져오는 것");
    for (const [v, t] of [["defs", "정의(식)"], ["values", "값(저장값)"]]) { const o = el(doc, "option", t); o.value = v; s.mode.append(o); }
    const button = (text, fn) => { const b = el(doc, "button", text); b.type = "button"; b.addEventListener("click", fn); return b; };
    s.apply = button("적용", () => apply(s));
    s.refresh = button("새로고침", () => show(s, "refresh"));
    s.open = button("문서 열기", () => open(s));
    s.watch = el(doc, "input"); s.watch.type = "checkbox";
    s.watch.setAttribute("aria-label", "원본이 바뀌면 자동 갱신");
    s.watch.addEventListener("change", () => setWatch(s));
    const watchBox = el(doc, "label"); watchBox.append(s.watch, el(doc, "span", " 원본이 바뀌면 자동 갱신"));
    s.names = el(doc, "div"); s.names.setAttribute("aria-label", "원본 이름 — 누르면 이름을 복사합니다");
    s.status = el(doc, "p"); s.status.setAttribute("role", "status");
    const hint = el(doc, "p", "문서 폴더 아래 .odpad 만 가져옵니다(구분 /). 값은 저장해 둔 값을 쓰고 새로고침할 때만 다시 읽습니다.");
    hint.style.color = "var(--text-muted)";
    states.set(row, s);
    paint(s);
    row.body.append(field("경로", s.path), field("가져오기", s.mode), s.apply, s.refresh, s.open, watchBox, s.status, s.names, hint);
    // 그려지기 전(다른 탭 문서·화면 밖 영역)에 온 원본 변경 알림이 있으면 첫 읽기를 그 새로고침으로 한다.
    if (host?.pending?.(row) && isWatching(s)) void show(s, "refresh", true);
    else void show(s, "load");
  }
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    if (s.busy) { s.again = true; return; }
    paint(s); void show(s, "load");
  }
  const def = {
    order: 95, label: "포함", draw, update, xref,
    menu: { id: "add-include", icon: "plus", label: "포함 영역 넣기", insert: () => ({ kind: "include" }) },
    print(doc, region) {
      const box = el(doc, "div");
      box.className = "pregion include";
      const spec = region.spec || {};
      const at = cachedAt(spec.cached_at);
      box.append(el(doc, "div", `포함: ${spec.path ?? "(경로 없음)"} · ${spec.mode === "values" ? "값" : "정의"}${at ? ` · ${at}` : ""}`));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("include", def);
  const api = {
    checkPath, build, describe, def, states, namesOf,
    connect(value) {
      if (value && (typeof value.open !== "function" || (value.pending !== undefined && typeof value.pending !== "function"))) throw Error("include 호스트 계약이 필요합니다");
      host = value;
    },
  };
  root.padInclude = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
