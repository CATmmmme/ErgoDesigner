// 요청 성공과 커밋은 다르다. 중요한 쓰기는 지원되는 엔진에서 strict 힌트를 쓴다.
export function writeTransaction(db, store) {
  try { return db.transaction(store, "readwrite", { durability: "strict" }); }
  catch (e) {
    if (!(e instanceof TypeError) && e.name !== "NotSupportedError") throw e;
    return db.transaction(store, "readwrite");
  }
}

export function commitWrite(db, store, change) {
  return new Promise((resolve, reject) => {
    const tx = writeTransaction(db, store);
    let result;
    tx.oncomplete = () => resolve(result?.result);
    tx.onerror = tx.onabort = () => reject(tx.error || new Error("저장 트랜잭션이 중단됐어요"));
    try { result = change(tx.objectStore(store)); }
    catch (e) { try { tx.abort(); } catch { /* 이미 끝난 트랜잭션 */ } reject(e); }
  });
}
