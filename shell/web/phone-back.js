// 안드로이드 뒤로 가기의 탭 쪽 순서(R0748 폰 2단계, 순수) — 껍데기(phone.js)가 쓴다. 앱 안에서 처리할 것(대화상자·팔레트·찾기 칸 닫기, 앱 안쪽 뒤로)은 그 앱 iframe 의 `__ergoBack()` 이 먼저 맡고
// (true 를 돌려주면 거기서 멈춘다 — docs/연동.md §21), 앱이 처리하지 않았을 때 이 순서가 이어진다:
//   ③ 앞서 보던 탭으로 간다 → ④ 첫 탭이면 "한 번 더 누르면 종료" 안내를 띄우고, 안내가 떠 있는 동안(EXIT_MS) 또 누르면 앱을 끝낸다(false 를 돌려준다).
export const EXIT_MS = 2000;

export class BackTrail {
  /** first: 처음 뜨는 탭(여기서 뒤로는 종료 안내) */
  constructor(first) {
    this.first = first;
    this.trail = []; // 앞서 보던 탭들(맨 끝이 바로 앞) — 같은 탭은 한 번만
    this.current = null;
    this.armedUntil = 0; // 종료 안내가 떠 있는 때까지(ms)
  }
  /** 탭을 보였다. back 이면 뒤로 가기로 온 것이라 떠난 탭을 쌓지 않는다 */
  visit(id, back = false) {
    if (id === this.current) return;
    this.trail = this.trail.filter((t) => t !== id); // 가는 탭은 '앞서 본 탭'이 아니다
    if (this.current && !back) {
      this.trail = this.trail.filter((t) => t !== this.current);
      this.trail.push(this.current);
    }
    this.current = id;
    this.armedUntil = 0;
  }
  /** 앱 안에서 뒤로를 처리했다 — 종료 안내를 거둔다 */
  disarm() { this.armedUntil = 0; }
  /** 앱이 처리하지 않은 뒤로. 돌려줌 {to}(그 탭으로 가라) | {warn}(안내를 띄워라) | {exit}(앱을 끝내라) */
  back(now) {
    while (this.trail.length) { const to = this.trail.pop(); if (to !== this.current) return { to }; }
    if (this.current && this.current !== this.first) return { to: this.first };
    if (now < this.armedUntil) { this.armedUntil = 0; return { exit: true }; }
    this.armedUntil = now + EXIT_MS;
    return { warn: true };
  }
}
