// 설정 한 틀(ErgoDesigner 껍데기 설정 탭, R0746 나2 2단계 — 설계 연동.md §20)에 노트 설정 창의 값을 알리고 받는 순수 부분 — DOM·네트워크를 안 만지고 `env`(app.js 가 만든 손잡이)만 쓴다(node 시험).
// 약속: `noteSettings(env)` → {ready, why?, rows} (껍데기가 설정 탭 '노트' 갈래에 그린다) · `applyNote(env, id, value)` → 바로 저장·반영하고 알릴 말 {text, level}|null 을 돌려준다.
// 값의 자리·열쇠는 그대로다: 카드 바탕 `odyssey.card`·원문 수정 `odyssey.rawEdit`(둘 다 NOTE_KEYS — 이 탭 localStorage 에 쓰면 settings_init.js 가 볼트·대기 목록 규칙대로 옮긴다),
// 실시간 미리보기·틀 폴더·새 노트 폴더·숨긴 폴더 보이기는 볼트 `.odyssey/app.json`(S.settings), 대표색은 색 파일(공유). 열쇠 이름은 바꾸지 않았다.
// 준비되기 전(booting·loading·start)에는 줄이 없고 값도 받지 않는다 — 읽지 못한 값을 기본값으로 덮어쓰는 길이 없다. 볼트 설정 영역이 보류(hold)면 NOTE_KEYS 두 줄만 끈다(R0743: 이번 실행은 그 영역을 건드리지 않는다).

export const HOLD_WHY = "볼트의 노트 설정 파일을 아직 못 읽어서 이번에는 건드리지 않아요 — 동기화가 끝난 뒤 다시 시작하면 여기서 바꿀 수 있어요.";
export const LOST_WHY = "볼트의 노트 설정 파일(.odyssey/app.json)을 읽지 못해 기본값으로 보여요 — 덮어쓰지 않으려고 바꿀 수 없게 했어요. 파일을 확인한 뒤 볼트를 다시 여세요.";
const WAIT = { booting: "노트가 시작하는 중이에요…", loading: "노트가 볼트를 읽는 중이에요…", start: "먼저 볼트를 여세요 — 노트 설정은 볼트마다 있어요." };

/** env: {phase, settings, lost(app.json 을 있는데 못 읽음), mode, card:{now,isDefault}, raw, accent:{b,swatches,isDefault}|null, tplDefault} */
export function noteSettings(env) {
  if (env.phase !== "ready" || !env.settings) return { ready: false, why: WAIT[env.phase] || WAIT.booting };
  const s = env.settings;
  const hold = env.mode === "hold" ? { disabled: true, why: HOLD_WHY } : {};
  // app.json 을 있는데 못 읽었으면 s 는 기본값 묶음일 뿐이다 — 실제 값처럼 보이지 않게 그 파일 칸은 끄고(쓰기도 거절) 까닭을 보인다(설계도 ③)
  const lost = env.lost ? { disabled: true, why: LOST_WHY } : {};
  const rows = [
    { id: "card", group: "모양", name: "카드 바탕", desc: "홈 카드 같은 카드 위에 얹는 바탕 진하기(0~60%). 고르면 바로 저장돼요. 내보내기·인쇄에는 들어가지 않아요.", type: "number", min: 0, max: 60, step: 1, unit: "%", value: env.card.now, reset: true, isDefault: env.card.isDefault, ...hold },
  ];
  if (env.accent) rows.push({ id: "accent", group: "모양", name: "대표색", desc: "포인트 색·배경 아이콘·창 아이콘의 색. 고르면 바로 저장돼요. 패드·허브는 같은 색 파일의 자기 줄을 따로 바꿔요.", type: "color", value: env.accent.b, swatches: env.accent.swatches, reset: true, isDefault: env.accent.isDefault });
  rows.push(
    { id: "live", group: "편집기", name: "실시간 미리보기", desc: "커서 없는 줄은 md 기호를 숨겨 꾸며 보여요.", type: "switch", value: s.livePreview !== false, ...lost },
    { id: "rawEdit", group: "편집기", name: "원문 수정", desc: "켜면 색 속성 {.색}·카드·열 원문도 커서가 가면 보이고 더블클릭으로 고쳐요. 끄면 '원문 고치기' 단추·우클릭으로만.", type: "switch", value: !!env.raw, ...hold },
    { id: "tpl", group: "파일·폴더", name: "틀 폴더", desc: "새 페이지 틀 목록에 나오는 폴더(볼트 안 경로). 입력을 마치면 바로 저장돼요.", type: "text", value: s.templateFolder ?? env.tplDefault, placeholder: env.tplDefault, ...lost },
    { id: "newfolder", group: "파일·폴더", name: "새 노트를 만들 폴더", desc: "비우면 볼트 맨 위(볼트 안 경로).", type: "text", value: s.newNoteFolder || "", placeholder: "비우면 볼트 맨 위", ...lost },
    { id: "hidden", group: "파일·폴더", name: "숨긴 폴더 보이기", desc: ".odyssey·.trash 를 탐색기에 보여요.", type: "switch", value: !!s.showHidden, ...lost },
    // 아직 한 틀로 옮기지 못한 것의 문 — 그래프 기본값(무리 목록·거르기 입력이 있는 폼)과 정보·라이선스, 노트 자체 동기화 칸
    { id: "graph", group: "더 보기", name: "그래프 기본값·정보·라이선스", desc: "그래프 기본값은 조건·색 목록이 있는 긴 폼이라 노트 안 창으로 열어요. 정보·라이선스·저작권도 거기 있어요.", type: "action", label: "노트에서 열기…" },
    { id: "syncpane", group: "더 보기", name: "노트 동기화", desc: "서버 연결과 기기 목록은 노트의 동기화 칸에서 다뤄요(디자이너 자료 동기화는 설정의 [동기화]).", type: "action", label: "동기화 칸 열기" },
  );
  return { ready: true, rows };
}

const err = (text) => ({ text, level: "error" });

/**
 * 값 하나를 바로 저장·반영한다. env 의 쓰기 손잡이: setCard(n|null)·setRaw(on)·setLive(on)·setAccent(hex|null)(async)·save()(async, 실패하면 던짐)·norm(path)·openGraph()·openSync()·after()(화면 새로 그리기).
 * 돌려줌: 알릴 말 {text, level}|null — 성공은 null(바뀐 값은 앱이 다시 알린다).
 */
export async function applyNote(env, id, value) {
  if (env.phase !== "ready" || !env.settings) return err("노트가 아직 준비되지 않아 바꾸지 않았어요.");
  const hold = env.mode === "hold";
  const s = env.settings;
  const isBool = typeof value === "boolean";
  // 볼트 app.json 칸 하나를 바꾸고 저장한다 — 못 쓰면(읽지 못한 파일을 덮지 않음 등) 메모리 값을 되돌린다
  const field = async (key, next, after) => {
    if (env.lost) return err(LOST_WHY);
    const had = s[key], hadOwn = Object.prototype.hasOwnProperty.call(s, key);
    s[key] = next;
    try { await env.save(); } catch (e) { if (hadOwn) s[key] = had; else delete s[key]; return err(String((e && e.message) || e)); }
    if (after) after();
    env.after?.();
    return null;
  };
  switch (id) {
    case "card":
      if (hold) return err(HOLD_WHY);
      if (value !== null && !(typeof value === "number" && Number.isFinite(value))) return err("카드 바탕은 숫자여야 해요.");
      env.setCard(value);
      return null;
    case "rawEdit":
      if (hold) return err(HOLD_WHY);
      if (!isBool) return err("켜기·끄기 값이 아니에요.");
      env.setRaw(value);
      return null;
    case "accent":
      if (!(value === null || typeof value === "string")) return err("대표색 값이 아니에요.");
      try { await env.setAccent(value); } catch (e) { return err(typeof e === "string" ? e : String((e && e.message) || "색을 바꾸지 못했어요.")); }
      return null;
    case "live":
      if (!isBool) return err("켜기·끄기 값이 아니에요.");
      return field("livePreview", value, () => env.setLive(value));
    case "hidden":
      if (!isBool) return err("켜기·끄기 값이 아니에요.");
      return field("showHidden", value);
    case "tpl": {
      if (typeof value !== "string") return err("폴더 이름이 아니에요.");
      let p;
      try { p = env.norm(value.trim()) || env.tplDefault; } catch { return err("틀 폴더는 볼트 안 경로여야 해요."); }
      return field("templateFolder", p);
    }
    case "newfolder": {
      if (typeof value !== "string") return err("폴더 이름이 아니에요.");
      let p;
      try { p = env.norm(value.trim()) || ""; } catch { return err("새 노트 폴더는 볼트 안 경로여야 해요."); }
      return field("newNoteFolder", p);
    }
    case "graph":
      if (value !== true) return err("열기 값이 아니에요.");
      env.openGraph();
      return null;
    case "syncpane":
      if (value !== true) return err("열기 값이 아니에요.");
      env.openSync();
      return null;
    default:
      return err("바꿀 수 없는 설정이에요.");
  }
}
