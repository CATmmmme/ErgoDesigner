// 신뢰 밖 코드 영역의 C2 머리띠. 실행 차단은 Rust 가 맡고 이 파일은 승인 동작만 제공한다.
(function (root) {
  function install(kinds, document, invoke) {
    kinds.register("untrusted_code", {
      label: "실행 승인 대기",
      tools: () => [],
      draw: () => false,
      keepNote: "신뢰하지 않은 문서의 코드 영역은 실행하지 않습니다 (unsupported)",
      band(row) {
        const band = document.createElement("div");
        const status = document.createElement("span");
        status.setAttribute("role", "status");
        const buttons = [];
        for (const [label, folder] of [["이 문서 신뢰", false], ["이 폴더 신뢰", true]]) {
          const button = document.createElement("button");
          button.className = "btn";
          button.textContent = label;
          button.onclick = async () => {
            for (const b of buttons) b.disabled = true;
            status.textContent = "";
            try {
              const result = await invoke("doc_trust", { id: row.view.document_id, folder });
              if (result) status.textContent = "신뢰했습니다. 다른 문서 탭으로 이동했다 돌아오면 결과가 표시됩니다.";
            } catch (e) {
              status.textContent = String(e);
            } finally {
              for (const b of buttons) b.disabled = false;
            }
          };
          buttons.push(button);
          band.append(button);
        }
        band.append(status);
        return band;
      },
    });
  }
  if (typeof module === "object" && module.exports) {
    module.exports = { install };
  } else {
    const attach = (kinds) => install(kinds, root.document, (...args) => root.__TAURI__.core.invoke(...args));
    if (root.padKinds) attach(root.padKinds);
    else Object.defineProperty(root, "padKinds", {
      configurable: true,
      get: () => undefined,
      set(kinds) {
        Object.defineProperty(root, "padKinds", { configurable: true, writable: true, value: kinds });
        attach(kinds);
      },
    });
  }
})(typeof window !== "undefined" ? window : globalThis);
