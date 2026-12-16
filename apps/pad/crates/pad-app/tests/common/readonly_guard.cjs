// 가짜 DOM 요소가 진짜 브라우저처럼 '읽기 전용 속성 대입'에서 던지게 한다(region-mount).
// 진짜 DOM 에서 textarea.type·select.type 은 getter 만 있어 `el.type = "text"` 가 TypeError("Cannot set property type of #<HTMLTextAreaElement> which has only a getter")다.
// 가짜 요소는 아무 속성이나 받아 이 오류를 못 잡아, 컨트롤 영역이 실제 앱에서 빈 네모로 남았다.
// 쓰는 법: 가짜 요소 클래스를 만든 뒤 `guardReadonly(El)` 한 줄. 요소의 태그는 `tagName`(없으면 `tag`) 로 읽는다.
// 출처: WHATWG HTML §4.10 — type(textarea·select·fieldset·output), form·labels·willValidate·validity·validationMessage(폼 컨트롤), list(input), selectedOptions(select), control(label) 은 getter 만.

const FORM_CONTROLS = ["input", "button", "textarea", "select", "fieldset", "output", "object", "meter", "progress"];
const READONLY = {
  type: ["textarea", "select", "fieldset", "output"],
  form: [...FORM_CONTROLS, "label", "legend", "option"],
  list: ["input"],
  labels: ["input", "button", "textarea", "select", "meter", "output", "progress"],
  willValidate: ["input", "button", "textarea", "select", "fieldset", "output", "object"],
  validity: ["input", "button", "textarea", "select", "fieldset", "output", "object"],
  validationMessage: ["input", "button", "textarea", "select", "fieldset", "output", "object"],
  selectedOptions: ["select"],
  control: ["label"],
};
const CTOR = { textarea: "HTMLTextAreaElement", select: "HTMLSelectElement", input: "HTMLInputElement", fieldset: "HTMLFieldSetElement", output: "HTMLOutputElement", label: "HTMLLabelElement", button: "HTMLButtonElement" };

const tagOf = (el) => String(el.tagName ?? el.tag ?? "").toLowerCase();

/** 읽기 전용 속성을 읽기 전용 태그에서만 던지는 접근자로 바꾼다. 그 밖의 태그는 일반 속성처럼 값을 저장한다. */
function guardReadonly(Class) {
  for (const [prop, tags] of Object.entries(READONLY)) {
    const slot = Symbol(prop);
    Object.defineProperty(Class.prototype, prop, {
      configurable: true,
      get() { return this[slot]; },
      set(value) {
        const tag = tagOf(this);
        if (tags.includes(tag)) throw new TypeError(`Cannot set property ${prop} of #<${CTOR[tag] ?? `HTML${tag}Element`}> which has only a getter`);
        Object.defineProperty(this, slot, { value, writable: true, configurable: true, enumerable: false });
      },
    });
  }
  return Class;
}

module.exports = { guardReadonly, READONLY };
