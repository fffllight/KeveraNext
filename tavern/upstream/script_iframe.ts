// Modified from JS-Slash-Runner 4.9.5 src/panel/script/iframe.ts, 2026-09-08.
// Fixed APK bootstrap replaces ST predefine/remote diagnostic scripts.
// 由于 vue 内使用 `</script>` 存在 bug, 不得不分开写
export function createScriptDocument(content: string, hostUrl: string) {
  return `<!DOCTYPE html>
<html>
<head>

<script src="${new URL('jquery.min.js', hostUrl)}"></script>
<script src="${new URL('vue.runtime.global.prod.js', hostUrl)}"></script>
<script src="${new URL('vue-router.global.prod.js', hostUrl)}"></script>
<script>parent.bindTavernFrame(window);</script>
</head>
<body>
<script type="module">
${content.match(/^\s*```[^\n]*\n(.*)\n```\s*$/is)?.[1] ?? content}
</script>
</body>
</html>
`;
}
