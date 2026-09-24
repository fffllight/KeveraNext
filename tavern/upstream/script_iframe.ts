// Modified from JS-Slash-Runner 4.9.5 src/panel/script/iframe.ts, 2026-09-08.
// Fixed APK bootstrap replaces ST predefine/remote diagnostic scripts.
// 由于 vue 内使用 `</script>` 存在 bug, 不得不分开写
export function createScriptDocument(content: string, hostUrl: string) {
  const source = content.match(/^\s*((`|~)\2{2,})(?!\2)[^\n]*\r?\n([\s\S]*?)\r?\n\1\2*\s*$/)?.[3] ?? content;
  // An HTML parser ends an inline script even when </script> occurs inside a
  // JavaScript string. Insert that source as text so its bytes stay unchanged.
  const module = /<\/script(?=[\s/>])/i.test(source)
    ? `<script data-ke-script-loader>
(() => {
  const script = document.createElement('script');
  script.type = 'module';
  script.textContent = ${JSON.stringify(source).replaceAll('<', '\\u003c')};
  document.body.append(script);
})();
</script>`
    : `<script type="module">\n${source}\n</script>`;
  return `<!DOCTYPE html>
<html>
<head>

<script src="${new URL('jquery.min.js', hostUrl)}"></script>
<script src="${new URL('vue.runtime.global.prod.js', hostUrl)}"></script>
<script src="${new URL('vue-router.global.prod.js', hostUrl)}"></script>
<script>parent.bindTavernFrame(window);</script>
</head>
<body>
${module}
</body>
</html>
`;
}
