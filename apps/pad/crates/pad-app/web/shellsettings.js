// 설정 한 틀(ErgoDesigner 껍데기 설정 탭, R0746 나2 2단계 — 설계 연동.md §20)에 패드 [배경 설정]의 값을 알리고 받는다. 탭 안(`window.__ergo` 가 있을 때)에서만 쓰이고, 단독판은 이 파일이 아무것도 안 한다.
// 약속: `window.__ergoSettings()` → {ready, why?, notice?, rows:[…]} (껍데기가 설정 탭에 그린다) · `window.__ergoSetSetting(id, value)` → 바로 저장·반영한다. 값은 사용자가 칸을 바꾼 때만 오고, 그리기는 값을 보내지 않는다(기본값으로 덮는 길 없음).
// 값의 자리·열쇠는 그대로다: 카드 바탕 `odyssey.pad.card`·설명 보이기 `odyssey.pad.explain`(둘 다 PAD_KEYS — 이 탭 localStorage 에 쓰면 settings_init.js 가 볼트·대기 목록 규칙대로 옮긴다)·대표색은 색 파일(공유).
// 볼트 설정 영역이 보류(hold: 기록은 있는데 파일을 못 읽음)면 두 줄을 끈다 — 이번 실행은 이 영역을 건드리지 않는다는 R0743 규칙(옛 prefs.rs 의 explain_view 와 같은 글).
(() => {
  if (!window.__ergo) return;
  const HOLD = "볼트의 패드 설정 파일을 아직 못 읽어서 이번에는 건드리지 않아요 — 동기화가 끝난 뒤 다시 시작하면 여기서 바꿀 수 있어요.";
  let seq = 0, notice = null;
  const tell = (text, level) => { notice = { text, level, seq: ++seq }; };
  const changed = () => { try { window.__ergoSettingsChanged?.(); } catch { /* 알리기는 덤 */ } };
  const held = () => window.__ergoSettingsMode === "hold";
  const parts = () => ({ bg: window.padBackground, ex: window.padExplain, ac: window.padAppColor });
  window.__ergoSettings = () => {
    const { bg, ex, ac } = parts();
    if (!bg || !ex) return { ready: false, why: "패드 화면이 아직 준비되지 않았어요.", notice };
    const off = held();
    const rows = [
      { id: "card", group: "배경", name: "카드 바탕", desc: "판 위 카드에 얹는 바탕 진하기(0~60%). 고르면 바로 저장돼요. PDF·인쇄에는 들어가지 않아요.", type: "number", min: bg.CARD.min, max: bg.CARD.max, step: bg.CARD.step, unit: "%", value: bg.cardNow(), disabled: off, why: off ? HOLD : undefined },
    ];
    const v = ac?.state?.();
    if (v && typeof v.b === "string") {
      rows.push({ id: "accent", group: "배경", name: "대표색", desc: "포인트 색·배경 아이콘·창 아이콘의 색. 노트·허브에서도 같은 색 파일의 자기 줄을 바꿔요. 계산서 속 색과 PDF·그림 내보내기는 그대로예요.", type: "color", value: v.b, swatches: (v.swatches || []).map((s) => s.hex), reset: true, isDefault: !!v.default });
    }
    rows.push({ id: "explain", group: "선정기 팩 결과", name: "[AI 제안]·가정·근거 설명 보이기", desc: "끄면 선정기 팩 결과·인쇄·내보내기에서 이 설명 글(AI 제안 표지·가정·출처·계산 사유)만 빠져요. 계산 값·단위·판정·주의와 문서 내용은 그대로예요. 영역 머리의 눈 단추와 같은 설정이고, 기본은 켬이에요.", type: "switch", value: ex.on(), disabled: off, why: off ? HOLD : undefined });
    return { ready: true, rows, notice };
  };
  window.__ergoSetSetting = (id, value) => {
    const { bg, ex, ac } = parts();
    try {
      if (!bg || !ex) tell("패드 화면이 아직 준비되지 않아 바꾸지 않았어요.", "error");
      else if (held() && (id === "card" || id === "explain")) tell(HOLD, "error");
      else if (id === "card" && typeof value === "number") bg.setCard(value);
      else if (id === "explain" && typeof value === "boolean") ex.set(value);
      else if (id === "accent" && ac?.setAccent && (value === null || typeof value === "string")) {
        ac.setAccent(value).then(changed, (e) => { tell(String(e?.message ?? e), "error"); changed(); });
        return;
      } else tell("바꿀 수 없는 설정이에요.", "error");
    } catch (e) { tell(String(e?.message ?? e), "error"); }
    changed();
  };
  // 눈 단추·색 값이 안에서 바뀌어도 설정 탭이 따라온다
  window.padExplain?.listen?.(changed);
  window.padAppColor?.listen?.(changed);
  // 화면이 준비된 뒤 한 번 알린다(껍데기는 불러온 1.5초 뒤에도 한 번 읽는다)
  window.addEventListener("load", changed);
})();
