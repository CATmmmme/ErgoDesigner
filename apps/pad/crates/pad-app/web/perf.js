// 측정 장치(docs/manual-test.md): 환경변수 ERGO_PAD_PERF=1 로 켠 앱에서만 app.js 가 start 를 부른다. 꺼져 있으면 시작 때 perf_enabled IPC 한 번 외에 처리기도 문구 변화도 없다.
// 키 지연 = keydown 의 e.timeStamp(OS 입력 시각에 가까움) → 그 키 뒤 첫 requestAnimationFrame 콜백 → 같은 프레임이 그려진 뒤의 setTimeout 0 시각.
// 한계: 화면 갱신 주기(60 Hz 면 16.7 ms)만큼의 수직동기 대기를 포함하므로 같은 키라도 0~1 프레임이 더해진다 — 표시 시각이 아니라 '프레임이 끝난 시각'이다.
// 실제 광학 지연(디스플레이 출력)은 못 잰다. 기준 값(design-plan 8.4 p50 ≤ 8 ms·p95 ≤ 16 ms)과 비교할 때 이 편향을 같이 적는다.
// 표본이 되는 키: 그 키의 keydown 뒤 keyup 전에 beforeinput 또는 input 이 일어난 것만(내용이 실제로 바뀐 키). 수식칸 `]` 이동·빈칸 Backspace 처럼 글을 안 바꾸는 키는 뺀다.
// 한계: 입력기가 keyup 뒤에 input 을 내면 그 키는 표본에서 빠진다.
window.padPerf = (() => {
  // nearest-rank 백분위(작은 표본용 단순 정의): 오름차순 n 개 중 ceil(p/100·n) 번째.
  const pct = (xs, p) => {
    const s = [...xs].sort((a, b) => a - b);
    return s[Math.max(0, Math.ceil((p / 100) * s.length) - 1)];
  };
  const editable = (t) => !!t && (t.isContentEditable || t.tagName === "TEXTAREA" || t.tagName === "INPUT" || t.tagName === "MATH-FIELD");
  // 글자를 만드는 키만 센다: 한 글자·Backspace·한글 조합 키(WebView2 가 'Process' 로 준다). 단축키(Ctrl·Alt·Meta)는 뺀다.
  const typing = (e) => !e.ctrlKey && !e.metaKey && !e.altKey && (e.key?.length === 1 || e.key === "Backspace" || e.key === "Process");

  // 주입 가능한 것: document·show(문자열을 화면에 낸다)·now·frame(콜백을 '프레임이 그려진 뒤'에 부른다)·max(최근 표본 수).
  // 돌려주는 reset() 은 표본을 모두 비운다(입력 위치를 바꿀 때마다 부른다 — 비우기 전에 시작한 측정은 버린다).
  function start({
    document,
    show,
    now = () => performance.now(),
    frame = (cb) => requestAnimationFrame(() => setTimeout(cb, 0)),
    max = 500,
  }) {
    let ms = [];
    let epoch = 0;
    let pending = null; // 아직 내용을 바꾸지 않은 마지막 글자 키의 keydown 시각
    const hint = "클릭하면 비움";
    const line = () =>
      ms.length
        ? `키 지연 n=${ms.length} · p50 ${pct(ms, 50).toFixed(1)} ms · p95 ${pct(ms, 95).toFixed(1)} ms (최근 ${max}개, 프레임 끝 기준 · ${hint})`
        : `키 지연 n=0 (${hint})`;
    const on = (type, fn) => document.addEventListener(type, fn, true); // 캡처: 수식칸(MathLive)이 이벤트를 삼키기 전에 받는다
    on("keydown", (e) => {
      pending = typing(e) && editable(e.target) ? (Number.isFinite(e.timeStamp) ? e.timeStamp : now()) : null;
    });
    on("keyup", () => (pending = null));
    const changed = () => {
      if (pending === null) return;
      const t0 = pending;
      const mine = epoch;
      pending = null;
      frame(() => {
        if (mine !== epoch) return;
        ms.push(now() - t0);
        if (ms.length > max) ms.shift();
        show(line());
      });
    };
    on("beforeinput", changed);
    on("input", changed);
    show(line()); // 켜졌다는 표시: 첫 키 전에도 글줄이 보인다
    return {
      now,
      reset: () => {
        epoch += 1;
        ms = [];
        pending = null;
        show(line());
      },
      pdfNote: (t0) => ` (측정: ${((now() - t0) / 1000).toFixed(1)} 초)`,
    };
  }

  return { pct, start };
})();
