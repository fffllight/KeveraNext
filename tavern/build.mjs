import { build } from 'esbuild';
import { copyFile, readFile, writeFile } from 'node:fs/promises';
const target = '../android/app/src/main/assets/tavern-host/';
await build({
  entryPoints: ['runtime.ts'], bundle: true, format: 'iife', globalName: 'KeveraRuntime',
  target: 'firefox155', outfile: `${target}runtime.js`,
  banner: { js: '/* Contains modified JS-Slash-Runner APIs (AFPL v9), SillyTavern macro/regex code (AGPL-3.0) and runtime libraries. See bundled LICENSE files and tavern/upstream. */' },
});
await copyFile('upstream/LICENSE', `${target}helper.LICENSE`);
await copyFile('upstream/st/LICENSE', `${target}sillytavern.LICENSE`);
await copyFile('node_modules/zod/LICENSE', `${target}zod.LICENSE`);
await copyFile('node_modules/async-wait-until/LICENSE', `${target}async-wait-until.LICENSE`);
await copyFile('node_modules/yaml/LICENSE', `${target}yaml.LICENSE`);
await writeFile(
  `${target}lodash-omitdeep.LICENSE`,
  (await readFile('node_modules/lodash-omitdeep/LICENSE', 'utf8')).replaceAll('\r\n', '\n'),
);
