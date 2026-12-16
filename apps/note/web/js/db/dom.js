// odb 화면(db/*) 공용 DOM 도우미 — cells·folderpage·toolbar 가 같은 사본을 따로 갖던 것(R0446).
export function el(doc, tag, text, cls) {
  const n = doc.createElement(tag);
  if (text !== undefined) n.textContent = String(text);
  if (cls) n.className = cls;
  return n;
}
export function btn(doc, text, action, label, cls = 'odb-button') {
  const b = el(doc, 'button', text, cls);
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  b.addEventListener('click', action);
  return b;
}
