// 앱 대표색·테마(R0660·R0662) 화면 시험 — 헤드리스 크롬 + 가짜 Tauri 로 ① 명령이 없으면(브라우저만) 기본색으로 남는지 ② 값을 받으면 CSS 변수(--acc-*)·배경 큰 아이콘(--ghost-img)이 바뀌는지
// ③ 설정 [창·알림] 의 '대표색' 한 줄(견본·자유 색·기본값·어두운 색 거절)과 ④ 앱이 보내는 `appcolor:changed` 를 본다.
// ⑤ 그 바로 위 '테마' 한 줄(어둡게·밝게 — 눌림·바로 반영·실패 글)과 시작 때 밝게로 저장돼 있는 채로 열림, 밖에서 테마가 바뀌었을 때(초점을 받은 앱의 알림 = 흉내 명령) 따라옴, 브라우저만일 때 조용히 어둡게로 남는지를 본다. 진짜 식·색 파일·창·트레이 아이콘은 Rust 시험(`crates/hub-plugin/src/accent.rs`)과 윈도 실기가 본다.
// ⑥ 1회차 결함 H1(읽는 도중 바뀐 테마를 알림이 이김 — 본 창·떠 있는 창)·H2(떼어 둔 설정 쪽이 계속 따라가고 리스너는 쪽을 없앨 때만 떨어짐).
// ⑦ DrawBOM 에서 온 사용자(`vars` 가 실려 옴): 변수가 그대로 얹히고, 허브에서 테마·대표색을 고르면 흔적 없이 떼어지며, 설정에서 [DrawBOM 색] 만 눌린 것으로 보이고 다시 누르면 처음 색인지. 안 실려 오면 뿌리에 아무것도 안 얹힘.
// 사용: node tests/web/accent_check.mjs <크롬 경로> <캡처 폴더>
import { launch, fixture } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/accent_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }

const inline = (A, name) => A.ev(`document.documentElement.style.getPropertyValue(${JSON.stringify(name)})`);
const computed = (A, name) => A.ev(`getComputedStyle(document.documentElement).getPropertyValue(${JSON.stringify(name)}).trim()`);
const paneBg = (A) => A.ev("getComputedStyle(document.querySelector('.pane')).backgroundImage");
const root = (A) => A.ev("document.documentElement.getAttribute('data-theme')");
const rgbOf = (A, sel, prop) => A.ev(`getComputedStyle(document.querySelector(${JSON.stringify(sel)})).${prop}`);

const LOOKS = JSON.parse(fixture("drawbom_look.json"));
const T = await launch(chrome, outDir, { mocks: ["mock_accent.js"], prelude: `window.__looks = ${JSON.stringify(LOOKS)};` }); // finish() 가 프로세스를 끝내므로 한 번만 띄운다 — 쿼리로 모의를 가른다
const { A, check, sleep } = T;
/** 화면 안 이벤트(drawbom:accent) 리스너 수 세기 — 새는 리스너를 본다(window.__accN) */
const SPY = `(() => { const set = new Set(); const add = window.addEventListener.bind(window), del = window.removeEventListener.bind(window);
  window.addEventListener = (t, f, o) => { if (t === "drawbom:accent") set.add(f); return add(t, f, o); };
  window.removeEventListener = (t, f, o) => { if (t === "drawbom:accent") set.delete(f); return del(t, f, o); };
  Object.defineProperty(window, "__accN", { get: () => set.size }); })()`;
try {
  await A.size(1360, 860);
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: SPY });

  // ───────── 1. 명령이 없는 환경(브라우저만) — 조용히 기본색
  {
    await T.open("?nocmd");
    check("명령이 없으면: 인라인 --acc-* 가 비어 있고 theme.css 원래 값(#9b5cff)이 쓰임", (await inline(A, "--acc-mid")) === "" && (await inline(A, "--ghost-img")) === "" && (await computed(A, "--acc-mid")) === "#9b5cff");
    const bg = await paneBg(A);
    check("명령이 없으면: 칸 배경에 원래 큰 아이콘(보라 9b5cff)이 그려짐", bg.includes("data:image/svg+xml") && bg.includes("%239b5cff"), bg.slice(0, 120));
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-win .set-pane .chk')", 4000);
    check("명령이 없으면: 설정 '대표색' 줄이 없음(다른 줄은 그대로)", !(await A.visible(".set-sw")) && (await A.texts(".set-h")).join("|").includes("화면"));
    check("명령이 없으면: '테마' 줄도 없고 문서 뿌리에 테마가 붙지 않음(조용히 어둡게)", !(await A.visible(".set-theme")) && !(await A.texts(".set-h")).includes("테마") && (await root(A)) === null);
  }

  // ───────── 2. 앱이 값을 주는 환경
  {
    await T.open();
    check("기본색 응답: 인라인 변수를 얹지 않음(기본 모양 그대로)", (await inline(A, "--acc-mid")) === "" && (await inline(A, "--acc-hi")) === "" && (await inline(A, "--ghost-img")) === "" && !(await paneBg(A)).includes("ff5c8a"));
    check("첫 화면 전에 app_colors 를 읽음", (await A.calls()).includes("app_colors"));

    // 설정 [창·알림] → 대표색 줄
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-sw')", 4000);
    const sw = await A.ev("[...document.querySelectorAll('.set-sw')].map((b) => b.getAttribute('title').split(' ')[1])");
    check("견본 8개 = 파랑·주황·청록·보라·회색·분홍·노랑·초록 색", sw.join() === "#2f86ff,#ff8f2e,#1fbfa6,#9b5cff,#a7b0bd,#ff5c8a,#f2c230,#5ad15a", sw.join());
    check("대표색 줄: 자유 색 고르개 1개 + [기본값] 단추 + 제목", (await A.ev("document.querySelectorAll('.set-win input.set-color[aria-label=\"대표색 직접 고르기\"]').length")) === 1 && (await A.texts(".set-win .btn")).includes("기본값") && (await A.texts(".set-h")).includes("대표색"));
    check("기본색이면 허브 보라 견본이 눌린 표시", (await A.ev("document.querySelector('.set-sw[title$=\"#9b5cff\"]').getAttribute('aria-pressed')")) === "true");
    await A.shot("ac-01-settings");

    // 견본 분홍 고르기 → 변수·배경 아이콘
    await A.click(".set-sw[title$=\"#ff5c8a\"]");
    await sleep(300);
    check("분홍 견본: app_color_set('#ff5c8a') 호출", JSON.stringify(await A.ev("window.__acc")) === '["#ff5c8a"]');
    check("--acc-hi·mid·lo 가 앱이 준 값으로", (await inline(A, "--acc-mid")) === "#ff5c8a" && (await inline(A, "--acc-hi")) === "#ff91b0" && (await inline(A, "--acc-lo")) === "#d14b71");
    const pri = await rgbOf(A, ".set-win .btn.pri", "backgroundImage");
    check("주 단추(.btn.pri)의 입체 채움이 분홍(acc-hi 255, 145, 176)으로 · 보라 흔적 없음", pri.includes("255, 145, 176") && pri.includes("255, 92, 138") && !pri.includes("155, 92, 255"), pri);
    const bg = await paneBg(A);
    check("칸 배경 큰 아이콘이 분홍으로(보라 흔적 없음)", bg.includes("%23ff5c8a") && bg.includes("%23ff91b0") && bg.includes("%23d14b71") && !bg.includes("9b5cff") && !bg.includes("c296ff"), bg.slice(0, 160));
    check("분홍 견본이 눌린 표시로 옮겨 가고 고르개 값도 분홍", (await A.ev("document.querySelector('.set-sw[title$=\"#ff5c8a\"]').getAttribute('aria-pressed')")) === "true" && (await A.ev("document.querySelector('.set-win input.set-color').value")) === "#ff5c8a");
    check("상태 글: 바꿨습니다", (await A.texts(".set-status")).join("").includes("대표색을 바꿨습니다"));
    await A.shot("ac-02-pink");

    // 어두운 색 거절(앱 글) — 변수는 그대로
    await A.ev("(() => { const i = document.querySelector('.set-win input.set-color'); i.value = '#101010'; i.dispatchEvent(new Event('change', { bubbles: true })); })(), true");
    await sleep(300);
    check("어두운 색: 앱의 거절 글이 상태 줄에 · 색은 그대로", (await A.texts(".set-status")).join("").includes("더 밝은 색을 골라 주세요") && (await inline(A, "--acc-mid")) === "#ff5c8a");
    check("거절 뒤 고르개가 지금 색으로 돌아옴", (await A.ev("document.querySelector('.set-win input.set-color').value")) === "#ff5c8a");

    // 기본값
    await A.clickText(".set-win .btn", "기본값");
    await sleep(300);
    check("기본값: app_color_set(null) · 인라인 변수가 모두 지워짐 · 원래 큰 아이콘", (await A.ev("window.__acc.slice(-1)[0]")) === null && (await inline(A, "--acc-mid")) === "" && (await inline(A, "--ghost-img")) === "" && (await paneBg(A)).includes("%239b5cff"));

    // 앱이 보내는 바뀜 이벤트(런처·다른 창이 바꿨다) — 설정을 닫고 본 화면이 따라가는지
    await A.ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })), true");
    await sleep(200);
    await A.ev("window.__emit('appcolor:changed', window.__accPink), true");
    check("appcolor:changed → 변수·배경 아이콘이 바뀜", (await inline(A, "--acc-mid")) === "#ff5c8a" && (await paneBg(A)).includes("%23ff5c8a"));
    await A.ev("window.__emit('appcolor:changed', Object.assign({}, window.__accPink, { is_default: true })), true");
    check("기본색 이벤트 → 다시 지워짐", (await inline(A, "--acc-mid")) === "");
    check("겹침·넘침 없음(1360×860)", (await A.audit()).length === 0, (await A.audit()).join("; "));
  }

  // ───────── 3. 이미 분홍으로 저장돼 있는 채로 시작 — 첫 화면부터 분홍
  {
    await T.open("?pink");
    check("시작 때 읽은 색이 얹힘(번쩍임 없이 첫 화면 전)", (await inline(A, "--acc-mid")) === "#ff5c8a" && (await paneBg(A)).includes("%23ff5c8a"));
    // 바로가기 글머리 대체색(tiles.js)은 대표색을 따른다 — 모듈을 직접 불러 값만 본다
    check("accentMid() 가 분홍", (await A.ev("import('/js/accent.js').then((m) => m.accentMid())")) === "#ff5c8a");
    await A.shot("ac-03-start-pink");
  }

  // ───────── 4. 테마(R0662) — 어둡게 · 밝게
  {
    await T.open();
    check("어둡게 시작: 문서 뿌리에 data-theme 이 없음(원래 모양 그대로)·--acc-ink 인라인 없음", (await root(A)) === null && (await inline(A, "--acc-ink")) === "");
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-theme')", 4000);
    const heads = await A.texts(".set-win .set-h");
    const iT = heads.indexOf("테마"), iC = heads.indexOf("대표색");
    check("'테마' 제목이 '대표색' 제목 바로 위", iT >= 0 && iC === iT + 1, heads.join("|"));
    const order = await A.ev("(() => { const q = (t) => [...document.querySelectorAll('.set-win .set-h')].find((e) => e.textContent === t); const th = q('테마'), co = q('대표색'); const line = th.nextElementSibling.nextElementSibling; return [line.classList.contains('set-line'), line.querySelectorAll('.set-theme').length, line.nextElementSibling === co]; })()");
    check("테마 줄: 단추 둘이 대표색 제목 바로 앞 줄에", order.join() === "true,2,true", order.join());
    check("단추 이름 = 어둡게 · 밝게", (await A.texts(".set-theme")).join("|") === "어둡게|밝게");
    const pressed = () => A.ev("[...document.querySelectorAll('.set-theme')].map((b) => b.getAttribute('aria-pressed')).join()");
    check("지금 값(어둡게)이 눌린 모양", (await pressed()) === "true,false");
    check("저장 단추 없음 — 테마 줄에 단추는 둘뿐", (await A.ev("document.querySelectorAll('.set-theme').length")) === 2 && (await A.texts(".set-win .btn")).filter((t) => /저장|적용/.test(t)).length === 0);
    await A.shot("ac-04-theme-dark");

    await A.clickText(".set-theme", "밝게");
    await sleep(300);
    check("밝게: app_theme_set('light') 한 번 호출", JSON.stringify(await A.ev("window.__accTheme.slice()")) === '["light"]');
    check("밝게: 문서 뿌리 data-theme=light · color-scheme light · 눌림이 옮겨 감", (await root(A)) === "light" && (await computed(A, "color-scheme")) === "light" && (await pressed()) === "false,true");
    check("밝게(기본색): --acc-ink 는 theme.css 값 표의 #4e2e80 · 큰 아이콘 .18", (await computed(A, "--acc-ink")) === "#4e2e80" && (await paneBg(A)).includes("opacity='.18'"), await paneBg(A));
    check("상태 글: 밝게 바꿨습니다", (await A.texts(".set-status")).join("").includes("밝게 바꿨습니다"));
    await A.shot("ac-05-theme-light");

    // 밝게 + 분홍 — ink 는 앱이 준 값(#802e45)
    await A.click(".set-sw[title$=\"#ff5c8a\"]");
    await sleep(300);
    check("밝게 + 분홍: --acc-ink 가 앱이 준 ink(#802e45) · data-theme 유지", (await inline(A, "--acc-ink")) === "#802e45" && (await root(A)) === "light");
    await A.clickText(".set-win .btn", "기본값");
    await sleep(300);
    check("기본값으로 돌리면 --acc-ink 인라인이 지워지고 밝게는 그대로", (await inline(A, "--acc-ink")) === "" && (await root(A)) === "light");

    // 밖(런처)에서 테마를 바꿈 — 초점을 받은 앱이 알림 하나로 색과 테마를 함께 보낸다(흉내)
    const reads0 = await A.ev("window.__accTheme.reads");
    await A.ev("window.__accOutside('dark'), true");
    check("밖에서 어둡게로: 문서 뿌리에서 data-theme 이 떨어지고 설정 눌림이 따라옴", (await root(A)) === null && (await pressed()) === "true,false");
    await A.ev("window.__accOutside('light'), true");
    check("밖에서 밝게로: 다시 붙고 눌림이 따라옴", (await root(A)) === "light" && (await pressed()) === "false,true");
    check("알림이 값을 실어 와서 따로 읽지 않음(app_colors 추가 호출 0)", (await A.ev("window.__accTheme.reads")) === reads0);

    await A.clickText(".set-theme", "어둡게");
    await sleep(300);
    check("어둡게: app_theme_set('dark') · 뿌리 속성 없음 · color-scheme 원래대로 · 큰 아이콘 .24", (await A.ev("window.__accTheme.slice(-1)[0]")) === "dark" && (await root(A)) === null && (await computed(A, "color-scheme")) !== "light" && (await paneBg(A)).includes("opacity='.24'"));
    check("겹침·넘침 없음(밝게 줄 포함 1360×860)", (await A.audit()).length === 0, (await A.audit()).join("; "));
  }

  // 밝게로 저장돼 있는 채로 시작 — 첫 화면부터 밝게
  {
    await T.open("?theme=light&pink");
    check("시작 때 읽은 테마·ink 가 얹힘", (await root(A)) === "light" && (await inline(A, "--acc-ink")) === "#802e45" && (await A.calls()).includes("app_colors"));
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-theme')", 4000);
    check("시작이 밝게면 설정 줄의 눌림도 밝게", (await A.ev("[...document.querySelectorAll('.set-theme')].map((b) => b.getAttribute('aria-pressed')).join()")) === "false,true");
  }

  // ───────── H1. 읽는 도중 밖에서 테마가 바뀌면(알림이 답보다 먼저 닿음) 늦게 온 옛 답이 새 알림을 덮지 않는다 — 본 창과 떠 있는 창 모두
  {
    await T.open("?race");
    check("H1 본 창: 읽는 도중 밝게로 바뀌어도 알림이 이긴다(늦게 온 어둡게 답이 덮지 않음)", (await root(A)) === "light", String(await root(A)));
    await A.send("Page.navigate", { url: T.base + "float/toolbox.html?kind=toolbox&race&payload=" + encodeURIComponent(JSON.stringify({ side: "left", ontop: false })) });
    await A.waitFor("window.__calls && window.__calls.includes('float_ready')", 8000);
    await sleep(200);
    check("H1 떠 있는 창: 같다", (await root(A)) === "light", String(await root(A)));
  }

  // ───────── H2. 설정 [창·알림] 쪽이 DOM 에서 떼어져도(다른 쪽으로 감) 이어서 따라가고, 리스너는 쪽을 없앨 때만 뗀다
  {
    await T.open();
    const N = () => A.ev("window.__accN");
    const n0 = await N();
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-theme')", 4000);
    check("H2 준비: 설정 [창·알림] 을 열면 이 쪽 리스너가 하나 늘어남", (await N()) === n0 + 1, `${n0} → ${await N()}`);
    await A.clickText(".set-nav-i", "시계"); await sleep(400);   // [창·알림] 쪽이 떼어짐
    await A.ev("window.__accOutside('light'), true"); await sleep(100);   // 떼어진 동안 밖에서 바뀜
    check("H2: 떼어진 동안 알림이 와도 리스너를 떼지 않음(쪽을 없애지 않았다)", (await N()) === n0 + 1, `${n0} → ${await N()}`);
    await A.ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })), true"); await sleep(300);
    check("H2: 설정 창을 닫아 쪽을 없애면 리스너도 떨어짐(새지 않음)", (await N()) === n0, `${n0} → ${await N()}`);
    // 쪽 요소가 화면에 붙지 않은 채 알림이 오고 나중에 붙어도 지금 값으로 맞는다
    const r = await A.ev(`(async () => {
      const { buildAccentRows } = await import('/js/conf/p_color.js');
      const rows = await buildAccentRows({ say() {} });
      const box = document.createElement('div');
      box.append(...rows.rows);
      window.__accOutside('dark');                      // 붙기 전에 바뀜
      document.body.append(box);                        // 이제 붙는다
      const p = [...box.querySelectorAll('.set-theme')].map((b) => b.getAttribute('aria-pressed')).join();
      rows.destroy(); box.remove();
      return p;
    })()`);
    check("H2: 떼어진(붙기 전) 채로 밖에서 어둡게로 바뀐 뒤 붙으면 눌림이 지금 값(어둡게)", r === "true,false", String(r));
  }

  // 쓰기 실패 — 앱의 오류 글을 대표색 줄과 같은 자리에 보이고 화면은 그대로
  {
    await T.open("?themefail");
    await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await A.waitFor("document.querySelector('.set-theme')", 4000);
    await A.clickText(".set-theme", "밝게");
    await sleep(300);
    const msg = (await A.texts(".set-status")).join("");
    check("실패: '테마를 바꾸지 못했습니다 — …' 글이 상태 줄에 · 화면과 눌림은 그대로", msg.includes("테마를 바꾸지 못했습니다") && msg.includes("모의 실패") && (await root(A)) === null && (await A.ev("[...document.querySelectorAll('.set-theme')].map((b) => b.getAttribute('aria-pressed')).join()")) === "true,false", msg);
  }

  // ───────── 5. DrawBOM 색(설정 ui.look) — 얹고, 허브에서 고르면 흔적 없이 뗀다
  {
    const style = () => A.ev("document.documentElement.getAttribute('style')");
    const settings = async () => { await A.ev("import('/js/settings.js').then((m) => m.openSettings('window')), true"); await A.waitFor("document.querySelector('.set-theme')", 4000); };
    const pressed = () => A.ev("document.querySelectorAll('.set-theme[aria-pressed=true], .set-theme.pri, .set-sw[aria-pressed=true]').length");
    await T.open();
    const plain = await style();
    check("regression_ 표시가 없으면 뿌리에 색 변수를 하나도 얹지 않음", Object.keys(LOOKS.dark.vars).concat("--ghost-img").every((k) => !(plain || "").includes(k + ":")), plain);
    const laid = async (name) => { const bad = []; for (const [k, v] of Object.entries(LOOKS[name].vars)) if ((await inline(A, k)) !== v) bad.push(k); return bad; };
    for (const [name, look] of Object.entries(LOOKS)) {
      await T.open(`?look=${name}`);
      const bad = await laid(name);
      check(`golden_ ${name}: 받은 변수 ${Object.keys(look.vars).length}개가 그대로 얹히고 밝기·큰 아이콘도 그 색`, !bad.length && (await root(A)) === (look.theme === "light" ? "light" : null) && (await paneBg(A)).includes(look.vars["--acc-mid"].slice(1)), bad.join());
    }
    await T.open();
    await settings();
    check("edge_ DrawBOM 에서 넘어오지 않은 PC 에는 [DrawBOM 색] 이 없음", (await A.texts(".set-theme")).join() === "어둡게,밝게", (await A.texts(".set-theme")).join());
    const picks = [["어둡게", () => A.clickText(".set-theme", "어둡게")], ["밝게", () => A.clickText(".set-theme", "밝게")], ["기본값", () => A.clickText(".set-win .btn", "기본값")]];
    for (const [name, pick] of picks) {
      await T.open("?look=light");
      await settings();
      check(`edge_ DrawBOM 색일 때 [DrawBOM 색] 만 눌린 것으로 보임(${name} 앞)`, (await pressed()) === 1 && (await A.texts(".set-theme[aria-pressed=true]")).join() === "DrawBOM 색" && (await A.ev("document.querySelector('.set-win input.set-color').value")) === LOOKS.light.vars["--acc-mid"]);
      await pick(); await sleep(300);
      check(`edge_ [${name}] 을 고르면 흔적 없이 허브 모양(뿌리 style 이 처음과 같음)·눌림이 돌아옴`, (await style()) === plain && (await root(A)) === (name === "밝게" ? "light" : null) && (await pressed()) >= 2, await style());
      await A.clickText(".set-theme", "DrawBOM 색"); await sleep(300);
      check(`golden_ [${name}] 뒤 [DrawBOM 색] 을 누르면 처음 색 그대로·그 단추만 눌림`, !(await laid("light")).length && (await root(A)) === "light" && (await pressed()) === 1 && (await A.ev("window.__accTheme.slice(-1)[0]")) === "drawbom" && (await A.texts(".set-status")).join("").includes("DrawBOM 색으로 바꿨습니다"));
    }
    await T.open("?look=cad");
    await A.ev("window.__accOutside('light'), true");
    check("regression_ 밖에서 테마가 바뀐 알림이 와도 DrawBOM 색 그대로", !(await laid("cad")).length && (await root(A)) === null);
    await A.ev("window.__emit('appcolor:changed', window.__accPink), true");
    check("edge_ 켠 뒤 분홍으로 바뀌면 분홍 변수만 남음", (await inline(A, "--acc-mid")) === "#ff5c8a" && (await inline(A, "--bg")) === "" && (await inline(A, "--acc-ink")) === "" && (await inline(A, "--primary")) === "");
  }
} finally { await T.finish(); }
