// .html 그려 보기에서 스크립트를 끈 경로 기억(R0690 후속) — 세션 메모리뿐이라 앱을 끄면 사라진다.
// 끈 이유 둘: "user" 사용자가 스위치로 끔(보기를 새로 만들어도[이름 바꾸기·바깥 변경·탭 전환] 끈 채로) · "restore" 앱을 켤 때(세션 중 볼트를 바꿔 다시 열 때도) 지난 탭
// 다시 열기로 열림 — 끝나지 않는 스크립트가 시작 때마다 앱을 멈추는 되풀이를 끊는다. restore 는 그 복원된 탭이 살아 있는 동안만 쓴다:
// 사용자가 켜거나 · 그 탭을 닫거나 · 그 파일을 직접(새 탭·이 탭에서 다른 데로 갔다 오며) 다시 열면 풀린다. 지우면 기억도 지운다.
// defaultOff(폰 껍데기, R0748): 사용자가 직접 켠 경로만 스크립트를 돌린다 — 볼트 안 .html 이 처음부터 돌지 않게 하는 한 겹(`on` 에 켠 경로를 기억).
export function htmlScripts({ defaultOff = false } = {}) {
  const off = new Map(); // 경로 → "user" | "restore"
  const on = new Set(); // defaultOff 일 때 사용자가 켠 경로
  return {
    isOn: (path) => (defaultOff ? on.has(path) : !off.has(path)),
    why: (path) => off.get(path) || (defaultOff && !on.has(path) ? "default" : null),
    set(path, v) { if (v) { off.delete(path); on.add(path); } else { off.set(path, "user"); on.delete(path); } },
    /** 지난 탭 다시 열기로 열리는 경로들은 스크립트를 끈 채로 연다(이미 사용자가 끈 것은 그대로) */
    restore(paths) { for (const p of paths) if (!off.has(p)) off.set(p, "restore"); },
    /** 복원 표시만 푼다(탭을 닫음·직접 다시 열음). 사용자가 끈 것은 그대로 */
    release(path) { if (off.get(path) === "restore") off.delete(path); },
    /** 지운 경로(폴더면 그 안 파일들도)의 기억을 버린다 — 같은 이름으로 다시 만든 파일이 끈 채로 열리지 않게 */
    forget(path) { for (const k of [...off.keys(), ...on]) if (k === path || k.startsWith(path + "/")) { off.delete(k); on.delete(k); } },
    /** 이름 바꾸기: 기억이 있으면 새 경로로, 없으면 새 경로에 있던 옛 기억을 지운다(덮어쓴 파일의 것) */
    move(from, to) {
      if (off.has(from)) { off.set(to, off.get(from)); off.delete(from); } else off.delete(to);
      if (on.has(from)) { on.add(to); on.delete(from); } else on.delete(to);
    },
    clear() { off.clear(); on.clear(); },
  };
}
