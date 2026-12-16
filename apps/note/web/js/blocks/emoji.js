// 이모지 고르기(3차 B): 콜아웃 아이콘·페이지 아이콘에 쓴다. 바깥 자료 없이 자주 쓰는 것만 한국어 열쇠말과 함께 둔다.
// 떠 있는 작은 칸 하나(popover)도 여기서 만든다 — 색 고르기가 쓴다.
import { isImeKeyEvent } from "../ime.js";
import { h } from "../ui.js";

export const EMOJI = [
  ["💡", "전구 생각 아이디어 팁 idea"], ["📌", "핀 고정 중요 pin"], ["⚠️", "주의 경고 warning"], ["❗", "느낌표 중요"], ["❓", "물음 질문 question"],
  ["✅", "체크 완료 끝 done"], ["❌", "엑스 아님 실패 no"], ["⭐", "별 즐겨찾기 star"], ["🔥", "불 급함 hot"], ["📝", "메모 노트 쓰기 note"],
  ["📄", "문서 페이지 page"], ["📁", "폴더 folder"], ["📎", "클립 첨부 파일 file"], ["🔖", "책갈피 북마크 bookmark"], ["📚", "책 공부 book"],
  ["📅", "달력 날짜 일정 calendar"], ["⏰", "시계 알람 시간 time"], ["⏳", "모래시계 기다림 wait"], ["🔒", "자물쇠 잠금 비밀 lock"], ["🔑", "열쇠 key"],
  ["🔍", "찾기 검색 돋보기 search"], ["🔗", "링크 고리 연결 link"], ["🧭", "나침반 방향 안내"], ["🗺️", "지도 계획 map"], ["🎯", "목표 과녁 goal"],
  ["🚀", "로켓 출시 시작 launch"], ["🛠️", "도구 수리 고침 tool"], ["⚙️", "설정 톱니 setting"], ["🧪", "시험 실험 test"], ["🐛", "벌레 버그 오류 bug"],
  ["💻", "컴퓨터 코드 노트북"], ["📱", "휴대폰 모바일 phone"], ["🖥️", "화면 모니터"], ["🧩", "퍼즐 조각 부품"], ["📦", "상자 꾸러미 배포 package"],
  ["📊", "막대 그래프 통계 chart"], ["📈", "오름 증가 상승 up"], ["📉", "내림 감소 하락 down"], ["💰", "돈 비용 money"], ["🧾", "영수증 기록"],
  ["✏️", "연필 고치기 edit"], ["🖊️", "펜 서명"], ["🗒️", "메모장"], ["📋", "클립보드 목록 할 일"], ["🗂️", "분류 정리"],
  ["💬", "말풍선 대화 댓글 chat"], ["📣", "알림 공지 확성기"], ["📢", "공지 발표"], ["✉️", "편지 메일 mail"], ["📞", "전화 call"],
  ["👍", "좋아요 찬성 ok"], ["👎", "싫어요 반대"], ["👀", "눈 보기 검토 review"], ["🙏", "부탁 감사"], ["👋", "인사 안녕 hello"],
  ["🙂", "미소 웃음"], ["😀", "웃음 기쁨"], ["😅", "땀 머쓱"], ["🤔", "생각 고민"], ["😢", "슬픔 눈물"],
  ["❤️", "하트 사랑 heart"], ["💙", "파란 하트"], ["💚", "초록 하트"], ["💛", "노란 하트"], ["💜", "보라 하트"],
  ["🔴", "빨강 원"], ["🟠", "주황 원"], ["🟡", "노랑 원"], ["🟢", "초록 원"], ["🔵", "파랑 원"],
  ["🟣", "보라 원"], ["⚫", "검정 원"], ["⚪", "흰 원"], ["🟥", "빨강 네모"], ["🟩", "초록 네모"],
  ["🏠", "집 홈 home"], ["🏢", "회사 건물 office"], ["🏫", "학교 school"], ["🌱", "새싹 시작 성장"], ["🌳", "나무 tree"],
  ["☀️", "해 맑음 sun"], ["🌙", "달 밤 moon"], ["⛅", "구름 날씨"], ["🌧️", "비 rain"], ["❄️", "눈 겨울 snow"],
  ["🍎", "사과 과일"], ["☕", "커피 휴식 coffee"], ["🍽️", "식사 밥"], ["🎉", "축하 파티 party"], ["🎁", "선물 gift"],
  ["🎨", "그림 디자인 색 art"], ["🎵", "음악 노래 music"], ["🎮", "게임 game"], ["📷", "사진 카메라 photo"], ["🎬", "영상 영화 video"],
  ["✈️", "비행기 여행 travel"], ["🚗", "자동차 car"], ["🏃", "달리기 운동"], ["💪", "힘 운동"], ["🧠", "뇌 생각 공부"],
  ["⚡", "번개 빠름 전기"], ["🔔", "종 알림 bell"], ["🏷️", "꼬리표 태그 tag"], ["♻️", "재활용 반복"], ["🔄", "새로 고침 반복"],
];

let pop = null;
/** 떠 있는 칸을 닫는다 */
export function closePopover() { if (pop) { pop.remove(); pop = null; } }

/** 떠 있는 칸 하나 — x·y(화면 좌표) 근처에 el 을 띄운다. 바깥을 누르거나 Esc 면 닫힌다 */
export function popover(x, y, el, { className = "" } = {}) {
  closePopover();
  pop = h("div", { class: "nb-pop " + className, role: "dialog" }, el);
  document.body.append(pop);
  const r = pop.getBoundingClientRect();
  pop.style.left = Math.max(8, Math.min(x, innerWidth - r.width - 8)) + "px";
  pop.style.top = Math.max(8, Math.min(y, innerHeight - r.height - 8)) + "px";
  return pop;
}
document.addEventListener("mousedown", (e) => { if (pop && !pop.contains(e.target)) closePopover(); }, true);
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e) && pop) { e.preventDefault(); e.stopPropagation(); closePopover(); } }, true);
export const popoverOpen = () => !!pop;

/** 열쇠말로 거르기 */
export function filterEmoji(q) {
  const s = String(q || "").trim().toLowerCase();
  if (!s) return EMOJI.map((e) => e[0]);
  return EMOJI.filter(([e, k]) => e === s || k.toLowerCase().includes(s)).map((e) => e[0]);
}

/** 이모지 고르기 칸을 띄운다. onPick(이모지 | "" 지우기) */
export function pickEmoji(x, y, onPick, { current = "" } = {}) {
  const grid = h("div", { class: "nb-emoji-grid", role: "listbox", "aria-label": "이모지" });
  const fill = (q) => {
    grid.replaceChildren(...filterEmoji(q).map((e) => h("button", { type: "button", class: "nb-emoji" + (e === current ? " on" : ""), role: "option", title: e, text: e,
      on: { click: () => { closePopover(); onPick(e); } } })));
    if (!grid.children.length) grid.append(h("div", { class: "nb-emoji-none", text: "맞는 이모지가 없어요 — 칸에 직접 넣어도 돼요(Enter)" }));
  };
  const search = h("input", { type: "search", class: "nb-emoji-q", placeholder: "찾기 또는 직접 넣기", "aria-label": "이모지 찾기",
    on: {
      input: () => fill(search.value),
      keydown: (e) => {
        if (e.key !== "Enter" || isImeKeyEvent(e)) return;
        e.preventDefault();
        const list = filterEmoji(search.value);
        const v = list.length ? list[0] : search.value.trim();
        if (v) { closePopover(); onPick(v); }
      },
    } });
  const clear = h("button", { type: "button", class: "btn nb-emoji-clear", text: "아이콘 빼기", on: { click: () => { closePopover(); onPick(""); } } });
  fill("");
  const p = popover(x, y, h("div", { class: "nb-emoji-box" }, h("div", { class: "nb-emoji-top" }, search, clear), grid), { className: "nb-emoji-pop" });
  search.focus();
  return p;
}
