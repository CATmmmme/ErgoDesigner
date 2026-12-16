# math.js 묶음 (2026-10-25)

`mathjs.bundle.js` 는 아래 고정 버전을 esbuild 0.28.2 로 한 파일 ESM 으로 묶은 것이다(`build-entry.js`: `create`·`all` 만 내보냄).
mathjs 는 Apache-2.0, 따라오는 꾸러미는 MIT — 전문과 mathjs NOTICE 는 `LICENSES.txt`.

| 꾸러미 | 버전 | 라이선스 |
|---|---|---|
| mathjs | 15.2.0 | Apache-2.0 |
| 따라옴 | complex.js 2.4.3, decimal.js 10.6.0, fraction.js 5.3.4, typed-function 4.2.2, seedrandom 3.0.5, escape-latex 1.2.0, javascript-natural-sort 0.7.1, tiny-emitter 2.1.0, @babel/runtime 7.29.10 | MIT |

`mathjs.bundle.js` 661,090 B, sha256 `e612aface1f9a276a3c42ff85a7032a19da15c747e1c57132ba58bbedcd8ae03`. 고친 곳 없음.

다시 묶기(빈 폴더에서):

```
npm init -y
npm install --ignore-scripts --save-exact mathjs@15.2.0 esbuild@0.28.2
npx esbuild build-entry.js --bundle --format=esm --minify --legal-comments=none --outfile=mathjs.bundle.js
```

안전(`web/js/blocks/calc.js`): 식은 mathjs `parse` 로 나무를 만든 뒤 허용한 마디·함수만 계산한다(eval 없음).
배열·범위·함수 정의·속성 접근·여러 문장은 거절, `import`·`createUnit`·`evaluate`·`parse`·`compile`·`simplify`·`derivative`·`resolve`·`config`·`chain` 등은 덮어써 막는다.
