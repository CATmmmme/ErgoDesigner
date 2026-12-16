// CSP connect-src 를 넓히지 않고 설치형 볼트 조각 읽기를 PDF.js 에 전달한다.
export function pdfRangeTransport(Base, size, read, failed) {
  let stopped = false, queue = Promise.resolve();
  const transport = new Base(size, new Uint8Array(), true);
  transport.abort = () => { stopped = true; };
  transport.requestDataRange = (begin, end) => {
    // 동시에 큰 IPC 버퍼 여러 개를 잡지 않도록 요청을 순서대로 처리한다.
    queue = queue.then(async () => {
      if (stopped) return;
      if (!Number.isSafeInteger(begin) || !Number.isSafeInteger(end) || begin < 0 || end > size || end <= begin) throw new Error("잘못된 PDF 읽기 범위예요.");
      const bytes = await read(begin, end);
      if (stopped) return;
      if (!(bytes instanceof Uint8Array) || bytes.length !== end - begin) throw new Error("PDF 파일 길이가 바뀌었어요. 다시 열어 주세요.");
      transport.onDataRange(begin, bytes);
    }).catch((error) => { if (!stopped) { stopped = true; failed(error); } });
  };
  return transport;
}
