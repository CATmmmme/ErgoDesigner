// 3차 A 페이지 모듈이 앱(app.js)에 묻는 고리. app.js 가 시작할 때 setPagesHost 로 한 번 채운다.
// 폴더 = DB(묶음 C): C 가 registerFolderDb({isFolderDb, openFolderDb}) 를 부르면 트리가 DB 아이콘을 보이고 누르면 그 함수를 부른다.
let H = null;
let folderDb = null;

export function setPagesHost(host) { H = host; }
export function pagesHost() {
  if (!H) throw new Error("페이지 모듈이 아직 앱에 이어지지 않았어요.");
  return H;
}

/** 묶음 C 의 폴더 DB 고리 등록 — {isFolderDb(path)→bool, openFolderDb(path)} */
export function registerFolderDb(api) { folderDb = api && typeof api.openFolderDb === "function" ? api : null; }
export function folderDbApi() { return folderDb; }
