import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';
import { webcrypto as crypto } from 'node:crypto';
import { messageMacroState } from '../tavern/macro_environment.js';

function runtime() {
  const window = new EventTarget();
  // Gecko has ErrorEvent; the host reports swallowed listener errors through it.
  class ErrorEvent extends Event { constructor(type, init = {}) { super(type); this.error = init.error; this.message = init.message ?? ''; } }
  const context = { window, console, Event, EventTarget, ErrorEvent, URL, TextEncoder, setTimeout, clearTimeout, crypto, structuredClone };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  // Host-level listeners (window error / unhandled rejection) live on this page.
  context.KeveraRuntime.testWindow = window;
  return context.KeveraRuntime;
}
function frame(name) { const value = new EventTarget(); value.name = name; return value; }
function deferred() { let resolve; const promise = new Promise(done => { resolve = done; }); return { promise, resolve }; }

test('frontend minimum viewport height follows the host while ordinary viewport units remain native', () => {
  const { replaceVhInContent } = runtime();
  const content = '<style>body{min-height:100vh}.app{height:100dvh}.dialog{min-height:50vh}</style>';
  assert.equal(replaceVhInContent(content), '<style>body{min-height:var(--TH-viewport-height)}.app{height:100dvh}.dialog{min-height:calc(var(--TH-viewport-height) * 0.5)}</style>');
  assert.equal(replaceVhInContent('<style>.app{height:100dvh}</style>'), '<style>.app{height:100dvh}</style>');
});

test('a script containing an HTML closing tag keeps its exact module source', () => {
  const { createScriptDocument } = runtime();
  const source = 'const markup = String.raw`</ScRiPt >`; window.markup = markup;';
  const html = createScriptDocument(source, 'https://host/');
  const loader = /<script data-ke-script-loader>([\s\S]*?)<\/script>/i.exec(html);
  assert.ok(loader);
  const appended = [];
  const document = { createElement: () => ({}), body: { append: value => appended.push(value) } };
  runInNewContext(loader[1], { document });
  assert.equal(appended.length, 1);
  assert.equal(appended[0].type, 'module');
  assert.equal(appended[0].textContent, source);
  assert.equal(createScriptDocument('window.ready = true;', 'https://host/').includes(
    '<script type="module">\nwindow.ready = true;\n</script>'), true);
});

test('script source unwraps Markdown fences with longer closers', () => {
  const { createScriptDocument } = runtime();
  for (const source of ['```js\nwindow.ready = true;\n````', '~~~js\nwindow.ready = true;\n~~~~']) {
    const html = createScriptDocument(source, 'https://host/');
    assert.ok(html.includes('<script type="module">\nwindow.ready = true;\n</script>'));
  }
  const invalid = '````js\nwindow.ready = true;\n```';
  assert.ok(createScriptDocument(invalid, 'https://host/').includes(invalid));
});

test('message document bootstrap targets the real head and preserves document order', () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function renderBlocks(messageId, message, blocks, revision) {');
  const end = source.indexOf('\n  function panelLive(messageId, revision) {', start);
  assert.ok(start >= 0 && end > start);
  const frame = { style: {}, setAttribute() {}, addEventListener() {} };
  const context = { document: { createElement: () => frame }, URL,
    location: { href: 'https://host/' }, KeveraRuntime: {
      replaceVhInContent: value => value, eventSource: { emit: async () => {} },
    }, fail: assert.fail };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderBlocks = renderBlocks;`, context);
  const html = '<!doctype html><!-- <head> note -->\n<html><head><title>Page</title></head><body>Hi</body></html>';
  context.renderBlocks(0, { role: 'assistant' }, [{ html, isDocument: true }], Symbol());
  assert.ok(frame.srcdoc.includes('<!-- <head> note -->'));
  assert.match(frame.srcdoc, /<html><head><meta charset="utf-8">/);
  const quotedHead = '<!doctype html><html><head data-label="a>b"><title>Page</title></head><body>Hi</body></html>';
  context.renderBlocks(0, { role: 'assistant' }, [{ html: quotedHead, isDocument: true }], Symbol());
  assert.match(frame.srcdoc, /<head data-label="a>b"><meta charset="utf-8">/);
  const singleQuotedHead = "<!doctype html><html><head data-label='a>b'><title>Page</title></head><body>Hi</body></html>";
  context.renderBlocks(0, { role: 'assistant' }, [{ html: singleQuotedHead, isDocument: true }], Symbol());
  assert.match(frame.srcdoc, /<head data-label='a>b'><meta charset="utf-8">/);
  const implicitHead = '<!doctype html><html lang="zh"><body>Hi</body></html>';
  context.renderBlocks(0, { role: 'assistant' }, [{ html: implicitHead, isDocument: true }], Symbol());
  assert.ok(frame.srcdoc.startsWith('<!doctype html><html lang="zh"><head><meta charset="utf-8">'));
  assert.match(frame.srcdoc, /<\/head><body>Hi<\/body>/);
  const bodyOnly = '<!doctype html><!-- <html lang="fake"> --><body>Hi</body>';
  context.renderBlocks(0, { role: 'assistant' }, [{ html: bodyOnly, isDocument: true }], Symbol());
  assert.ok(frame.srcdoc.startsWith('<!doctype html><head><meta charset="utf-8">'));
  assert.match(frame.srcdoc, /<\/head><!-- <html lang="fake"> --><body>Hi<\/body>/);
  const scriptHead = '<!doctype html><html><body><script>const tag = "<head>";</script></body></html>';
  context.renderBlocks(0, { role: 'assistant' }, [{ html: scriptHead, isDocument: true }], Symbol());
  assert.ok(frame.srcdoc.startsWith('<!doctype html><html><head><meta charset="utf-8">'));
  assert.match(frame.srcdoc, /<\/head><body><script>const tag = "<head>";<\/script>/);
});

test('fixed native bridge carries heterogeneous JSON arrays as strings in both directions', () => {
  let listener; let receive; let transmitted; let response;
  const window = { addEventListener: (_event, fn) => { listener = fn; }, postMessage: value => { response = value; } };
  const port = {
    postMessage: value => { assert.equal(typeof value.json, 'string'); transmitted = JSON.parse(value.json); },
    onMessage: { addListener: fn => { receive = fn; } },
    onDisconnect: { addListener: () => {} }, disconnect: assert.fail,
  };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-bridge/bridge.js', import.meta.url), 'utf8'), {
    window, browser: { runtime: { connectNative: () => port } },
  });
  const payload = { id: 'r', args: { ordered_prompts: [{ role: 'system', content: 'A' }, 'user_input'], data: [1, null, { nested: [false, 'x'] }] } };
  listener({ source: window, data: { channel: 'kevera-request', payload } });
  assert.deepEqual(transmitted, payload);
  receive({ json: JSON.stringify({ id: 'r', result: payload.args.data }) });
  assert.equal(response.channel, 'kevera-response');
  assert.deepEqual(JSON.parse(JSON.stringify(response.payload)), { id: 'r', result: payload.args.data });
  for (const routed of [{ id: 'r', error: 'invalid_input' }, { event: { type: 'started' } },
    { display: { locale_changed: true } }, { flush: 'checkpoint' }, { stopBound: true }]) {
    receive({ json: JSON.stringify(routed) });
    assert.deepEqual(JSON.parse(JSON.stringify(response.payload)), routed);
  }
});

test('malformed native bridge output notifies the host without a disconnect callback', () => {
  const posted = []; let receive; let onDisconnect; let disconnects = 0;
  const window = { addEventListener: () => {}, postMessage: value => posted.push(value) };
  const port = {
    postMessage: assert.fail,
    onMessage: { addListener: fn => { receive = fn; } },
    onDisconnect: { addListener: fn => { onDisconnect = fn; } },
    disconnect: () => { disconnects++; },
  };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-bridge/bridge.js', import.meta.url), 'utf8'), {
    window, browser: { runtime: { connectNative: () => port } },
  });
  receive({ json: '{' });
  assert.equal(disconnects, 1);
  assert.deepEqual(posted.map(value => value.channel), ['kevera-disconnected']);
  onDisconnect();
  assert.deepEqual(posted.map(value => value.channel), ['kevera-disconnected']);
});

test('unroutable native JSON disconnects instead of leaving a trigger pending', () => {
  for (const json of ['null', '[]', '{}', '{"id":"r"}']) {
    const posted = []; let receive; let disconnects = 0;
    const window = { addEventListener: () => {}, postMessage: value => posted.push(value) };
    const port = {
      postMessage: assert.fail,
      onMessage: { addListener: fn => { receive = fn; } },
      onDisconnect: { addListener: () => {} },
      disconnect: () => { disconnects++; },
    };
    runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-bridge/bridge.js', import.meta.url), 'utf8'), {
      window, browser: { runtime: { connectNative: () => port } },
    });
    receive({ json });
    assert.equal(disconnects, 1, json);
    assert.deepEqual(posted.map(value => value.channel), ['kevera-disconnected'], json);
  }
});

test('upstream script API shares persisted trees, scoped buttons and script data', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const calls = []; const notifications = [];
  const queue = globalThis.createTavernVariables({}, [], () => { throw Error('wrong storage owner'); }, assert.fail, lodash);
  const scripts = host.initializeScripts({ character: {
    scope: 'character', owner: 'character:c', revision: 'r0', epoch: 'e', enabled: false,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Counter', content: '// source', data: { count: 0 },
      futureField: { keep: true }, button: { enabled: true, buttons: [], futureButton: 7 },
      export_with: { data: true, button: true, futureExport: 'kept' } }],
  } }, queue, async (method, args) => {
    assert.equal(method, 'replaceScripts');
    assert.equal(args.change.revision, `r${calls.length}`);
    calls.push(structuredClone(args)); return { revision: `r${calls.length}` };
  }, () => notifications.push('changed'), lodash);
  const iframe = frame('TH-script--Counter--s');
  queue.attachScripts(scripts);
  const api = host.bindScripts(iframe, 's');
  assert.equal(scripts.enabledScripts().length, 0);
  scripts.stores.character.enabled = true;
  assert.equal(api.getScriptName(), 'Counter');
  const event = api.getButtonEvent('Increment');
  api.replaceScriptButtons([{ name: 'Increment', visible: true }]);
  const events = host.bind(iframe); let clicked = 0;
  events.eventOnButton('Increment', () => clicked++);
  await host.eventSource.emit(event); assert.equal(clicked, 1);
  queue.api.replaceVariables({ count: 1 }, { type: 'script', script_id: 's' });
  const cloned = queue.api.getVariables({ type: 'script', script_id: 's' }); cloned.count = 99;
  assert.equal(queue.api.getVariables({ type: 'script', script_id: 's' }).count, 1);
  await queue.flush();
  assert.equal(calls.length, 3);
  assert.equal(calls[2].change.trees[0].data.count, 1);
  assert.equal(calls[1].change.trees[0].button.buttons[0].name, 'Increment');
  assert.deepEqual(calls[2].change.trees[0].futureField, { keep: true });
  assert.equal(calls[2].change.trees[0].button.futureButton, 7);
  assert.equal(calls[2].change.trees[0].export_with.futureExport, 'kept');
  assert.equal(api.getAllEnabledScriptButtons().s[0].button_id, event);
  iframe.dispatchEvent(new Event('pagehide'));
  await host.eventSource.emit(event); assert.equal(clicked, 1);
  scripts.stores.character.enabled = false; await queue.flush();
  assert.equal(scripts.enabledScripts().length, 0);
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.equal(api.getScriptButtons().length, 0);
  assert.throws(() => queue.bindFrame('s').getVariables({ type: 'script' }), /tavern_conflict/);
  assert.throws(() => queue.bindFrame('s').replaceVariables({ count: 2 }, { type: 'script' }), /tavern_conflict/);
  assert.equal(notifications.length, 4);
});

test('script folder and button extensions survive editing a known field', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const host = runtime(); let saved;
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'folder', id: 'folder', name: 'Old', enabled: true,
      futureFolder: { keep: true }, scripts: [{ type: 'script', id: 'child', name: 'Child',
        button: { enabled: true, buttons: [{ name: 'Click', visible: true, futureButtonItem: 3 }] } }] }],
  } }, { ensureReady() {}, enqueue: work => work() }, async (_method, args) => {
    saved = structuredClone(args.change.trees);
    return { revision: 'r1' };
  }, () => {}, lodash);
  scripts.stores.global.script_trees[0].name = 'Edited';
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(saved[0].name, 'Edited');
  assert.deepEqual(saved[0].futureFolder, { keep: true });
  assert.equal(saved[0].scripts[0].button.buttons[0].futureButtonItem, 3);
});

test('explicit script button targets change the named script', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: ['first', 'second'].map(id => ({ type: 'script', id, enabled: true, name: id, content: '' })),
  } }, queue, async (_method, args) => { writes.push(structuredClone(args)); return { revision: `r${writes.length}` }; }, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--first--first'), 'first');
  api.replaceScriptButtons('second', [{ name: 'remote', visible: true }]);
  assert.equal(scripts.enabledScripts().find(script => script.id === 'first').button.buttons.length, 0);
  assert.equal(scripts.enabledScripts().find(script => script.id === 'second').button.buttons[0].name, 'remote');
  api.appendInexistentScriptButtons('second', [{ name: 'another', visible: true }]);
  assert.deepEqual(Array.from(scripts.enabledScripts().find(script => script.id === 'second').button.buttons, button => button.name), ['remote', 'another']);
  const messageApi = host.bindScripts(frame('TH-message--0--0'));
  assert.throws(() => messageApi.replaceScriptButtons('second', []), /script API requires a script iframe/);
  assert.throws(() => messageApi.appendInexistentScriptButtons('second', []), /script API requires a script iframe/);
  await queue.flush();
  assert.equal(writes.length, 2);
  assert.equal(writes.at(-1).change.trees[0].button.buttons.length, 0);
  assert.deepEqual(writes.at(-1).change.trees[1].button.buttons.map(button => button.name), ['remote', 'another']);
});

test('invalid script buttons and info reject before poisoning the shared queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const calls = []; const errors = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '' }],
  } }, queue, async (_method, args) => {
    calls.push(args);
    const tree = args.change.trees[0];
    const buttons = tree.button.buttons;
    if (typeof tree.info !== 'string') throw new Error('invalid_input: script info must be text');
    if (buttons.some(button => typeof button.name !== 'string' || typeof button.visible !== 'boolean')) {
      throw new Error('invalid_input: invalid script button');
    }
    return { revision: 'r1' };
  }, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--Script--s'), 's');
  assert.throws(() => api.replaceScriptButtons([{ name: 'Bad', visible: 'yes' }]), /invalid/i);
  assert.throws(() => api.appendInexistentScriptButtons([{ name: 'Bad', visible: 'yes' }]), /invalid/i);
  assert.throws(() => api.replaceScriptInfo(123), /tavern_invalid_script_info/);
  assert.equal(api.getScriptButtons().length, 0);
  assert.equal(api.getScriptInfo(), '');
  assert.equal(calls.length, 0);
  assert.equal(errors.length, 0);
  api.replaceScriptButtons([{ name: 'Good', visible: true }]);
  await queue.flush();
  assert.equal(calls.length, 1);
  assert.equal(api.getScriptButtons()[0].name, 'Good');
});

test('script variable writes read back the JSON value sent to Core', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); let submitted;
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '' }],
  } }, queue, async (_method, args) => { submitted = JSON.parse(JSON.stringify(args)); return { revision: 'r1' }; }, () => {}, lodash);
  queue.attachScripts(scripts);
  queue.api.replaceVariables({ hp: NaN, optional: undefined }, { type: 'script', script_id: 's' });
  const read = queue.api.getVariables({ type: 'script', script_id: 's' });
  assert.equal(read.hp, null);
  assert.equal(Object.hasOwn(read, 'optional'), false);
  await queue.flush();
  assert.equal(submitted.change.trees[0].data.hp, read.hp);
});

test('direct script tree edits read back the JSON value sent to Core', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); let submitted;
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '', data: { values: [1, 2] } }],
  } }, queue, async (_method, args) => {
    submitted = JSON.parse(JSON.stringify(args)); return { revision: 'r1' };
  }, () => {}, lodash);
  const data = scripts.stores.global.script_trees[0].data;
  data.score = NaN;
  data.optional = undefined;
  delete data.values[0];
  assert.equal(data.score, null);
  assert.equal(Object.hasOwn(data, 'optional'), false);
  assert.deepEqual(Array.from(data.values), [null, 2]);
  await queue.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(data)), submitted.change.trees[0].data);
  data.values.length = 4;
  assert.deepEqual(Array.from(data.values), [null, 2, null, null]);
  delete data.values[20];
  assert.equal(data.values.length, 4);
  data.values[6] = 7;
  assert.deepEqual(Array.from(data.values), [null, 2, null, null, null, null, 7]);
  await queue.flush();
  assert.deepEqual(Array.from(data.values), submitted.change.trees[0].data.values);
  data['__proto__'] = { marker: 'stored' };
  assert.equal(Object.hasOwn(data, '__proto__'), true);
  await queue.flush();
  assert.deepEqual(JSON.parse(JSON.stringify(data)), submitted.change.trees[0].data);
  const api = host.bindScripts(frame('TH-script--Script--s'), 's');
  assert.throws(() => api.getScriptTrees({ type: 'toString' }), /tavern_unsupported: scripts\.toString/);
  assert.throws(() => api.replaceScriptTrees([], { type: '__proto__' }), /tavern_unsupported: scripts\.__proto__/);
  assert.equal(Object.hasOwn(Object.prototype, 'script_trees'), false);
  api.replaceScriptTrees([{ type: 'script', id: 's', enabled: true, name: 'Script', content: '',
    data: { score: NaN } }], { type: 'global' });
  assert.equal(api.getScriptTrees({ type: 'global' })[0].data.score, null);
  await queue.flush();
  assert.equal(submitted.change.trees[0].data.score, null);
});

test('script tree splice sends one valid state to Core', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = createTavernVariables({}, [], assert.fail, () => {}, lodash);
  const writes = [];
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: ['a', 'b', 'c'].map(id => ({ type: 'script', id, enabled: true, name: id, content: '' })),
  } }, queue, async (_method, args) => {
    const ids = args.change.trees.map(tree => tree.id);
    assert.equal(new Set(ids).size, ids.length, 'Core rejects duplicate script IDs');
    writes.push(ids);
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  scripts.stores.global.script_trees.splice(0, 1);
  await queue.flush();
  assert.deepEqual(writes, [['b', 'c']]);
});

test('script tree sort comparator cannot mutate raw entries past validation', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const writes = [];
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: ['a', 'b'].map(id => ({ type: 'script', id, enabled: true, name: id, content: '' })),
  } }, queue, async (_method, args) => {
    writes.push(args.change.trees.map(tree => tree.id));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const trees = scripts.stores.global.script_trees;
  assert.throws(() => trees.sort((left, right) => { right.id = left.id; return 0; }),
    /tavern_invalid_script_tree_identity/);
  assert.deepEqual(Array.from(trees, tree => tree.id), ['a', 'b']);
  await queue.flush();
  assert.equal(writes.length, 0);
  trees[0].name = 'updated';
  await queue.flush();
  assert.deepEqual(writes, [['a', 'b']]);
});

test('removed script data array elements cannot mutate a surviving alias without saving', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const writes = [];
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '',
      data: { items: Object.fromEntries(['pop', 'shift', 'splice'].map(method =>
        [method, [{ count: 0 }, { count: 1 }]])) } }],
  } }, queue, async (_method, args) => {
    writes.push(structuredClone(args.change.trees[0].data.items));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const items = scripts.stores.global.script_trees[0].data.items;
  const removed = [];
  for (const method of ['pop', 'shift', 'splice']) {
    const array = items[method];
    array.copyWithin(1, 0, 1);
    removed.push(method === 'splice' ? array.splice(1, 1)[0] : array[method]());
  }
  await queue.flush();
  assert.deepEqual(writes.at(-1), { pop: [{ count: 0 }], shift: [{ count: 0 }], splice: [{ count: 0 }] });
  const saved = writes.length;
  for (const value of removed) value.count = 7;
  for (const method of ['pop', 'shift', 'splice']) assert.equal(items[method][0].count, 0);
  await queue.flush();
  assert.equal(writes.length, saved);
});

test('duplicate script tree identities reject before poisoning the shared queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const calls = []; const errors = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  const host = runtime();
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 'original', enabled: true, name: 'Original', content: '' }],
  }, character: {
    scope: 'character', owner: 'character:c', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 'other', enabled: true, name: 'Other', content: '' }],
  } }, queue, async (_method, args) => {
    calls.push(args);
    const ids = args.change.trees.flatMap(tree => tree.type === 'folder'
      ? [tree.id, ...tree.scripts.map(script => script.id)] : [tree.id]);
    if (new Set(ids).size !== ids.length) throw new Error('invalid_input: duplicate script identity');
    return { revision: 'r1' };
  }, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--Original--original'), 'original');
  const tree = scripts.stores.global.script_trees[0];
  assert.throws(() => api.replaceScriptTrees([tree, { ...tree }], { type: 'global' }),
    /tavern_invalid_script_tree_identity/);
  assert.throws(() => api.replaceScriptTrees([{ type: 'folder', id: 'same', scripts: [
    { type: 'script', id: 'same', enabled: true, name: 'Child', content: '' },
  ] }], { type: 'global' }), /tavern_invalid_script_tree_identity/);
  assert.throws(() => api.replaceScriptTrees([{ ...tree, id: 'other' }], { type: 'global' }),
    /tavern_invalid_script_tree_identity/);
  assert.equal(scripts.stores.global.script_trees.length, 1);
  assert.equal(calls.length, 0);
  assert.equal(errors.length, 0);
  api.replaceScriptTrees([{ ...tree, name: 'Updated' }], { type: 'global' });
  await queue.flush();
  assert.equal(calls.length, 1);
});

test('direct script tree edits reject duplicate identities before queuing a write', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const errors = []; const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 'first', enabled: true, name: 'First', content: '' }],
  } }, queue, async (_method, args) => {
    writes.push(args.change.trees.map(tree => tree.id));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const trees = scripts.stores.global.script_trees;
  assert.throws(() => trees.push({ type: 'script', id: 'first', enabled: true, name: 'Duplicate', content: '' }),
    /tavern_invalid_script_tree_identity/);
  assert.deepEqual(Array.from(trees, tree => tree.id), ['first']);
  trees.push({ type: 'script', id: 'second', enabled: true, name: 'Second', content: '' });
  await queue.flush();
  assert.throws(() => { trees[1].id = 'first'; }, /tavern_invalid_script_tree_identity/);
  assert.deepEqual(Array.from(trees, tree => tree.id), ['first', 'second']);
  await queue.flush();
  assert.deepEqual(writes, [['first', 'second']]);
  assert.deepEqual(errors, []);
});

test('direct script tree edits reject invalid fields before queuing a write', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const errors = []; const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 'first', enabled: true, name: 'First', content: '' }],
  } }, queue, async (_method, args) => {
    writes.push(args.change.trees[0]);
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const tree = scripts.stores.global.script_trees[0];
  assert.throws(() => { tree.enabled = 'yes'; }, /tavern_invalid_script_tree/);
  assert.equal(tree.enabled, true);
  assert.throws(() => { tree.data = []; }, /tavern_invalid_script_tree/);
  assert.equal(JSON.stringify(tree.data), '{}');
  assert.throws(() => tree.button.buttons.push({ name: 'Broken', visible: 'yes' }),
    /tavern_invalid_script_tree/);
  assert.equal(tree.button.buttons.length, 0);
  tree.enabled = false;
  await queue.flush();
  assert.equal(writes.length, 1);
  assert.equal(writes[0].enabled, false);
  assert.deepEqual(errors, []);
});

test('oversized script edits reject before poisoning the shared queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  let calls = 0;
  const errors = [];
  const queue = createTavernVariables({}, [], assert.fail, error => errors.push(error), lodash);
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '' }],
  } }, queue, async (_method, args) => {
    calls++;
    if (Buffer.byteLength(JSON.stringify(args.change)) > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    return { revision: 'r1' };
  }, () => {}, lodash);
  const oversized = '界'.repeat(4 * 1024 * 1024);
  const tree = scripts.stores.global.script_trees[0];
  assert.throws(() => { tree.content = oversized; }, /tavern_invalid_script_tree/);
  assert.equal(tree.content, '');
  assert.throws(() => { scripts.stores.global.script_trees = [{ ...tree, content: oversized }]; },
    /tavern_invalid_script_tree/);
  assert.equal(scripts.stores.global.script_trees[0].content, '');
  const trees = scripts.stores.global.script_trees;
  assert.throws(() => trees.push({ type: 'script', id: 'extra', enabled: true, name: 'Extra', content: oversized }),
    /tavern_invalid_script_tree/);
  assert.equal(trees.length, 1);
  assert.throws(() => { scripts.stores.global.enabled = 'yes'; }, /tavern_invalid_script_tree/);
  assert.equal(scripts.stores.global.enabled, true);
  assert.equal(calls, 0);
  scripts.stores.global.script_trees[0].content = 'valid';
  await queue.flush();
  assert.equal(calls, 1);
  assert.deepEqual(errors, []);
});

test('direct script insertion and replacement fill fields read before the next snapshot', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const scripts = host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true, trees: [],
  } }, queue, async (_method, args) => {
    writes.push(args.change.trees);
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const trees = scripts.stores.global.script_trees;
  trees.push({ type: 'folder', id: 'folder', enabled: true, name: 'Folder' });
  assert.deepEqual(Array.from(scripts.enabledScripts()), []);
  assert.equal(trees[0].scripts.length, 0);
  trees[0].scripts.push({ type: 'script', id: 'child', enabled: true, name: 'Child', content: '' });
  assert.equal(scripts.enabledScripts()[0].button.buttons.length, 0);
  await queue.flush();
  assert.equal(writes.at(-1)[0].scripts[0].button.buttons.length, 0);
  scripts.stores.global.script_trees = [{ type: 'script', id: 'replacement', enabled: true, name: 'Replacement', content: '' }];
  assert.equal(scripts.enabledScripts()[0].button.buttons.length, 0);
  await queue.flush();
  assert.equal(writes.at(-1)[0].button.buttons.length, 0);
});

test('a detached script tree reference cannot report a successful write', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const writes = [];
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 'old', enabled: true, name: 'Old', content: '', data: { count: 0 } }],
  } }, queue, async (_method, args) => {
    writes.push(structuredClone(args.change.trees));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const store = scripts.stores.global;
  const stale = store.script_trees[0].data;
  store.script_trees = [{ type: 'script', id: 'new', enabled: true, name: 'New', content: '', data: { count: 1 } }];
  await queue.flush();

  assert.throws(() => { stale.count = 2; }, /tavern_conflict/);
  await queue.flush();
  assert.equal(writes.length, 1);
  assert.equal(store.script_trees[0].data.count, 1);

  const current = store.script_trees[0];
  const detachedData = current.data;
  current.data = { count: 3 };
  await queue.flush();
  assert.throws(() => { detachedData.count = 4; }, /tavern_conflict/);
  assert.equal(writes.length, 2);
  assert.equal(current.data.count, 3);
});

test('script tree descriptors preserve nested writes and reject structural mutation', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const writes = [];
  const scripts = runtime().initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '', data: { nested: { count: 0 } } }],
  } }, queue, async (_method, args) => {
    writes.push(structuredClone(args.change.trees));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const data = scripts.stores.global.script_trees[0].data;
  const prototype = Object.getPrototypeOf(data);
  const nested = Object.getOwnPropertyDescriptor(data, 'nested').value;
  nested.count = 2;
  await queue.flush();
  assert.equal(writes.length, 1);
  assert.equal(writes[0][0].data.nested.count, 2);
  data.nested = { count: 3 };
  await queue.flush();
  assert.throws(() => { nested.count = 4; }, /tavern_conflict/);
  assert.throws(() => Object.defineProperty(data, 'score', { value: 1, enumerable: true }), /tavern_unsupported/);
  assert.throws(() => Object.setPrototypeOf(data, { inherited: true }), /tavern_unsupported/);
  assert.throws(() => Object.preventExtensions(data), /tavern_unsupported/);
  assert.equal(Object.hasOwn(data, 'score'), false);
  assert.equal(Object.getPrototypeOf(data), prototype);
  await queue.flush();
});

test('an async script tree updater cannot overwrite a later edit', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Original', content: '' }],
  } }, queue, async (_method, args) => {
    writes.push(structuredClone(args)); return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--Original--s'), 's');
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = api.updateScriptTreesWith(async trees => {
    trees[0].name = 'Stale';
    await gate;
    return trees;
  }, { type: 'global' });
  const latest = api.getScriptTrees({ type: 'global' });
  latest[0].name = 'Latest';
  api.replaceScriptTrees(latest, { type: 'global' });
  await queue.flush();
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(api.getScriptTrees({ type: 'global' })[0].name, 'Latest');
  assert.equal(writes.length, 1);
});

test('an async script tree updater cannot write into a newly selected character with identical trees', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const trees = [{ type: 'script', id: 's', enabled: true, name: 'Shared', content: '' }];
  const snapshot = owner => ({ character: { scope: 'character', owner, revision: 'r0', epoch: 'e', enabled: true, trees } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--Shared--s'), 's');
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = api.updateScriptTreesWith(async current => {
    current[0].name = 'Stale';
    await gate;
    return current;
  }, { type: 'character' });
  host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash);
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(api.getScriptTrees({ type: 'character' })[0].name, 'Shared');
  await queue.flush();
  assert.equal(writes.length, 0);
});

test('an async script button updater cannot overwrite a later button edit', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  host.initializeScripts({ global: {
    scope: 'global', owner: 'global', revision: 'r0', epoch: 'e', enabled: true,
    trees: [{ type: 'script', id: 's', enabled: true, name: 'Script', content: '',
      button: { enabled: true, buttons: [{ name: 'Original', visible: true }] } }],
  } }, queue, async (_method, args) => {
    writes.push(structuredClone(args)); return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  const api = host.bindScripts(frame('TH-script--Script--s'), 's');
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = api.updateScriptButtonsWith(async buttons => {
    buttons[0].name = 'Stale';
    await gate;
    return buttons;
  });
  api.replaceScriptButtons([{ name: 'Latest', visible: true }]);
  await queue.flush();
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(api.getScriptButtons()[0].name, 'Latest');
  assert.equal(writes.length, 1);
});

test('an old script iframe cannot edit buttons of a replacement with the same script id', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const trees = [{ type: 'script', id: 's', enabled: true, name: 'Shared', content: '',
    button: { enabled: true, buttons: [{ name: 'Original', visible: true }] } }];
  const snapshot = owner => ({ character: { scope: 'character', owner, revision: 'r0', epoch: 'e', enabled: true, trees } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash);
  const oldApi = host.bindScripts(frame('TH-script--Shared--s'), 's');
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = oldApi.updateScriptButtonsWith(async buttons => {
    buttons[0].name = 'Stale';
    await gate;
    return buttons;
  });
  host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash);
  oldApi.replaceScriptButtons([{ name: 'Direct stale edit', visible: true }]);
  oldApi.appendInexistentScriptButtons([{ name: 'Stale append', visible: true }]);
  oldApi.replaceScriptInfo('Stale info');
  release();
  await assert.rejects(stale, /tavern_conflict/);
  const current = host.bindScripts(frame('TH-script--Shared--s'), 's');
  assert.equal(current.getScriptButtons()[0].name, 'Original');
  assert.equal(current.getScriptInfo(), '');
  await queue.flush();
  assert.equal(writes.length, 0);
  host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash);
  current.replaceScriptButtons([{ name: 'Current edit', visible: true }]);
  await queue.flush();
  assert.equal(current.getScriptButtons()[0].name, 'Current edit');
  assert.equal(writes.length, 1);
});

test('an old script iframe cannot replace trees of a newly selected character', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const tree = name => ({ type: 'script', id: 's', enabled: true, name, content: '' });
  const snapshot = owner => ({ character: { scope: 'character', owner, revision: 'r0', epoch: 'e',
    enabled: true, trees: [tree('Shared')] } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash);
  const old = host.bindScripts(frame('TH-script--Shared--s'), 's');
  host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash);
  assert.throws(() => old.replaceScriptTrees([tree('Stale')], { type: 'character' }), /tavern_conflict/);
  await queue.flush();
  assert.equal(host.bindScripts(frame('TH-script--Shared--s'), 's').getScriptTrees({ type: 'character' })[0].name, 'Shared');
  assert.equal(writes.length, 0);
});

test('a disabled script iframe cannot edit trees after its frame is removed', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const tree = { type: 'script', id: 's', enabled: true, name: 'Shared', content: '' };
  const snapshot = enabled => ({ character: {
    scope: 'character', owner: 'character:same', revision: 'r0', epoch: 'e', enabled, trees: [tree],
  } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  host.initializeScripts(snapshot(true), queue, send, () => {}, lodash);
  const oldFrame = frame('TH-script--Shared--s');
  const old = host.bindScripts(oldFrame, 's');
  host.initializeScripts(snapshot(false), queue, send, () => {}, lodash);
  assert.equal(host.isBoundScriptCurrent(oldFrame), false);
  assert.throws(() => old.replaceScriptTrees([{ ...tree, name: 'Stale' }], { type: 'character' }), /tavern_conflict/);
  await queue.flush();
  assert.equal(host.bindScripts(frame('TH-script--Shared--s'), 's').getScriptTrees({ type: 'character' })[0].name, 'Shared');
  assert.equal(writes.length, 0);
});

test('a disabled script can save its script variables during pagehide', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({ chat: { version: {
    scope: { type: 'chat' }, owner: 'chat:c', revision: 'r0', epoch: 'e',
  }, variables_json: '{}' } }, [], assert.fail, assert.fail, lodash);
  const tree = { type: 'script', id: 's', enabled: true, name: 'Shared', content: '', data: { count: 0 } };
  const snapshot = enabled => ({ character: {
    scope: 'character', owner: 'character:same', revision: 'r0', epoch: 'e', enabled, trees: [tree],
  } });
  let scripts = host.initializeScripts(snapshot(true), queue, async (_method, args) => {
    writes.push(structuredClone(args.change.trees));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  queue.attachScripts(scripts);
  const iframe = frame('TH-script--Shared--s');
  host.bindScripts(iframe, 's');
  const bound = queue.bindFrame('s', null, () => host.isBoundScriptCurrent(iframe));
  scripts = host.initializeScripts(snapshot(false), queue, async (_method, args) => {
    writes.push(structuredClone(args.change.trees));
    return { revision: `r${writes.length}` };
  }, () => {}, lodash);
  queue.attachScripts(scripts);
  let pagehideError, allDuringPagehide;
  iframe.addEventListener('pagehide', () => {
    try {
      bound.replaceVariables({ count: 1 }, { type: 'script' });
      bound.insertOrAssignVariables({ count: 2 }, { type: 'script' });
      allDuringPagehide = bound.getAllVariables();
    }
    catch (error) { pagehideError = error; }
  });
  iframe.dispatchEvent(new Event('pagehide'));
  assert.ifError(pagehideError);
  assert.equal(allDuringPagehide.count, 2);
  await queue.flush();
  assert.equal(writes.length, 2);
  assert.equal(writes.at(-1)[0].data.count, 2);
  await new Promise(resolve => setTimeout(resolve, 0));
  assert.throws(() => bound.replaceVariables({ count: 2 }, { type: 'script' }), /tavern_conflict/);
  assert.throws(() => bound.getAllVariables(), /tavern_conflict/);
});

test('a disabled script can save buttons and info during pagehide', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const tree = { type: 'script', id: 's', enabled: true, name: 'Shared', content: '', info: 'Before',
    button: { enabled: true, buttons: [{ name: 'Original', visible: true }] } };
  const snapshot = enabled => ({ character: {
    scope: 'character', owner: 'character:same', revision: 'r0', epoch: 'e', enabled, trees: [tree],
  } });
  const send = async (_method, args) => {
    writes.push(structuredClone(args.change.trees)); return { revision: `r${writes.length}` };
  };
  host.initializeScripts(snapshot(true), queue, send, () => {}, lodash);
  const iframe = frame('TH-script--Shared--s');
  const api = host.bindScripts(iframe, 's');
  host.initializeScripts(snapshot(false), queue, send, () => {}, lodash);
  let observed, pagehideError;
  iframe.addEventListener('pagehide', () => {
    try {
      observed = [api.getScriptName(), api.getScriptInfo(), api.getScriptButtons().map(button => button.name)];
      api.replaceScriptButtons([{ name: 'Saved', visible: true }]);
      api.appendInexistentScriptButtons([{ name: 'Added', visible: true }]);
      api.replaceScriptInfo('After');
    } catch (error) { pagehideError = error; }
  });
  iframe.dispatchEvent(new Event('pagehide'));
  assert.ifError(pagehideError);
  assert.deepEqual(JSON.parse(JSON.stringify(observed)), ['Shared', 'Before', ['Original']]);
  await queue.flush();
  assert.deepEqual(writes.at(-1)[0].button.buttons.map(button => button.name), ['Saved', 'Added']);
  assert.equal(writes.at(-1)[0].info, 'After');
  await new Promise(resolve => setTimeout(resolve, 0));
  api.replaceScriptInfo('Too late');
  host.initializeScripts(snapshot(true), queue, send, () => {}, lodash);
  api.replaceScriptButtons([{ name: 'Too late', visible: true }]);
  api.replaceScriptInfo('Still too late');
  await queue.flush();
  assert.equal(api.getScriptName(), '');
  assert.equal(writes.length, 3);
});

test('a script iframe stays stale after pagehide even when the same script is reenabled', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const tree = { type: 'script', id: 's', enabled: true, name: 'Shared', content: '' };
  const snapshot = enabled => ({ character: {
    scope: 'character', owner: 'character:same', revision: 'r0', epoch: 'e', enabled, trees: [tree],
  } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  host.initializeScripts(snapshot(true), queue, send, () => {}, lodash);
  const oldFrame = frame('TH-script--Shared--s');
  const old = host.bindScripts(oldFrame, 's');
  host.initializeScripts(snapshot(false), queue, send, () => {}, lodash);
  oldFrame.addEventListener('pagehide', () => old.replaceScriptTrees([tree], { type: 'character' }));
  oldFrame.dispatchEvent(new Event('pagehide'));
  await queue.flush();
  await new Promise(resolve => setTimeout(resolve, 0));
  host.initializeScripts(snapshot(true), queue, send, () => {}, lodash);
  assert.equal(host.isBoundScriptCurrent(oldFrame), false);
  assert.throws(() => old.replaceScriptTrees([{ ...tree, name: 'Stale' }], { type: 'character' }), /tavern_conflict/);
  await queue.flush();
  assert.equal(writes.length, 1);
});

test('a script tree updater cannot finish after its iframe changes owner', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = []; const gate = deferred();
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const tree = (id, name) => ({ type: 'script', id, enabled: true, name, content: '' });
  const snapshot = owner => ({
    global: { scope: 'global', owner: 'global', revision: 'g0', epoch: 'e', enabled: true, trees: [tree('g', 'Global')] },
    character: { scope: 'character', owner, revision: 'c0', epoch: 'e', enabled: true, trees: [tree('s', 'Character')] },
  });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'g1' }; };
  host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash);
  const old = host.bindScripts(frame('TH-script--Character--s'), 's');
  const update = old.updateScriptTreesWith(async trees => {
    await gate.promise;
    trees[0].name = 'Stale';
    return trees;
  }, { type: 'global' });
  host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash);
  gate.resolve();
  await assert.rejects(update, /tavern_conflict/);
  await queue.flush();
  assert.equal(writes.length, 0);
});

test('an old script iframe cannot update variables of a replacement with the same script id', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const trees = [{ type: 'script', id: 's', enabled: true, name: 'Shared', content: '', data: { count: 1 } }];
  const snapshot = owner => ({ character: { scope: 'character', owner, revision: 'r0', epoch: 'e', enabled: true, trees } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  queue.attachScripts(host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash));
  const oldFrame = frame('TH-script--Shared--s'); host.bindScripts(oldFrame, 's');
  const oldVariables = queue.bindFrame('s', undefined, () => host.isBoundScriptCurrent(oldFrame));
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = oldVariables.updateVariablesWith(async value => {
    value.count = 2;
    await gate;
    return value;
  }, { type: 'script' });
  queue.attachScripts(host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash));
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.throws(() => oldVariables.replaceVariables({ count: 3 }, { type: 'script' }), /tavern_conflict/);
  const current = queue.bindFrame('s');
  assert.equal(current.getVariables({ type: 'script' }).count, 1);
  await queue.flush();
  assert.equal(writes.length, 0);
});

test('a direct async script variable update cannot write into a new owner with identical data', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const trees = [{ type: 'script', id: 's', enabled: true, name: 'Shared', content: '', data: { count: 1 } }];
  const snapshot = owner => ({ character: { scope: 'character', owner, revision: 'r0', epoch: 'e', enabled: true, trees } });
  const send = async (_method, args) => { writes.push(structuredClone(args)); return { revision: 'r1' }; };
  queue.attachScripts(host.initializeScripts(snapshot('character:old'), queue, send, () => {}, lodash));
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = queue.api.updateVariablesWith(async value => {
    await gate;
    value.count = 2;
    return value;
  }, { type: 'script', script_id: 's' });
  queue.attachScripts(host.initializeScripts(snapshot('character:new'), queue, send, () => {}, lodash));
  release();
  await assert.rejects(stale, /tavern_conflict/);
  await queue.flush();
  assert.equal(queue.api.getVariables({ type: 'script', script_id: 's' }).count, 1);
  assert.equal(writes.length, 0);
});

// These tests exercise the actual adapted event API, not a DOM compatibility shim.
test('upstream events preserve awaited/synchronous dispatch and frame cleanup', async () => {
  const host = runtime(); const a = frame('a'); const b = frame('b');
  const api = host.bind(a); const other = host.bind(b); const gate = deferred(); const order = [];
  api.eventOn('custom', async () => { order.push('a'); await gate.promise; order.push('after'); });
  other.eventOn('custom', () => order.push('b'));
  const emitted = api.eventEmit('custom');
  assert.deepEqual(order, ['a']); gate.resolve(); await emitted;
  assert.deepEqual(order, ['a', 'after', 'b']); order.length = 0;
  assert.equal(api.eventEmitAndWait('custom'), undefined);
  assert.deepEqual(order, ['a', 'b']); await Promise.resolve();
  a.dispatchEvent(new Event('pagehide')); order.length = 0;
  await other.eventEmit('custom'); assert.deepEqual(order, ['b']);
  // WORLDINFO_SCAN_DONE stays refused: ST emits it from its recursion loop with a
  // payload listeners may mutate to steer the scan, and Kevera's scan is a
  // different implementation, so a listener here would be dead or lying.
  assert.throws(() => api.eventOn(host.tavern_events.WORLDINFO_SCAN_DONE, () => {}), /tavern_unsupported/);
  // WORLD_INFO_ACTIVATED is a real projection, so registering it is allowed.
  api.eventOn(host.tavern_events.WORLD_INFO_ACTIVATED, () => {});
  let calls = 0;
  const registration = other.eventOn('stoppable', () => calls++);
  registration.stop(); await other.eventEmit('stoppable'); assert.equal(calls, 0);
  const once = other.eventOnce('one', () => calls++);
  once.stop(); await other.eventEmit('one'); assert.equal(calls, 0);
  other.eventOnce('one', () => calls++);
  await other.eventEmit('one'); await other.eventEmit('one'); assert.equal(calls, 1);
});

test('unloading an old iframe does not clear a replacement with the same name', async () => {
  const host = runtime(); const oldFrame = frame('TH-script--Same--s'); const newFrame = frame(oldFrame.name);
  const oldApi = host.bind(oldFrame); const newApi = host.bind(newFrame);
  const calls = [];
  oldApi.eventOn('replacement', () => calls.push('old'));
  newApi.eventOn('replacement', () => calls.push('new'));
  oldFrame.dispatchEvent(new Event('pagehide'));
  await newApi.eventEmit('replacement');
  assert.deepEqual(calls, ['new']);
  newFrame.dispatchEvent(new Event('pagehide'));
  calls.length = 0;
  await newApi.eventEmit('replacement');
  assert.deepEqual(calls, []);
});

test('one-shot async listeners finish before the next listener and emit resolves', async () => {
  const host = runtime(); const api = host.bind(frame('once-order')); const gate = deferred(); const order = [];
  api.eventOnce('once-order', async () => { order.push('once'); await gate.promise; order.push('finished'); });
  api.eventOn('once-order', () => order.push('next'));
  const emitted = api.eventEmit('once-order');
  await Promise.resolve();
  assert.deepEqual(order, ['once']);
  gate.resolve(); await emitted;
  assert.deepEqual(order, ['once', 'finished', 'next']);
  await api.eventEmit('once-order');
  assert.deepEqual(order, ['once', 'finished', 'next', 'next']);
});

test('synchronous event dispatch reports a rejected async listener', async () => {
  const host = runtime(); const api = host.bind(frame('sync-rejection'));
  const reported = [];
  host.testWindow.addEventListener('error', event => reported.push(event.error));
  const failure = new Error('listener failed');
  api.eventOn('sync-rejection', async () => { throw failure; });
  assert.equal(api.eventEmitAndWait('sync-rejection'), undefined);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(reported, [failure]);
});

test('an expired event handle cannot stop a later registration of the same listener', async () => {
  const host = runtime(); const api = host.bind(frame('stale-handle'));
  let calls = 0;
  const listener = () => { calls++; };
  const expired = api.eventOnce('stale-handle', listener);
  await api.eventEmit('stale-handle');
  const current = api.eventOn('stale-handle', listener);
  expired.stop();
  await api.eventEmit('stale-handle');
  assert.equal(calls, 2);
  current.stop();
});

test('one-shot and persistent registrations of the same listener have independent lifetimes', async () => {
  const host = runtime(); const api = host.bind(frame('mixed-listener'));
  let calls = 0;
  const listener = () => { calls++; };
  const once = api.eventOnce('mixed-listener', listener);
  const persistent = api.eventOn('mixed-listener', listener);
  await api.eventEmit('mixed-listener');
  assert.equal(calls, 2);
  await api.eventEmit('mixed-listener');
  assert.equal(calls, 3);
  once.stop();
  await api.eventEmit('mixed-listener');
  assert.equal(calls, 4);
  persistent.stop();
  await api.eventEmit('mixed-listener');
  assert.equal(calls, 4);
});

test('duplicate event handles stop independently and removal by listener clears the rest', async () => {
  const host = runtime(); const api = host.bind(frame('duplicate-listener'));
  let calls = 0;
  const listener = () => { calls++; };
  const first = api.eventOn('duplicate-listener', listener);
  api.eventOn('duplicate-listener', listener);
  first.stop();
  await api.eventEmit('duplicate-listener');
  assert.equal(calls, 1);
  api.eventRemoveListener('duplicate-listener', listener);
  await api.eventEmit('duplicate-listener');
  assert.equal(calls, 1);
});

test('eventMakeFirst moves an existing listener without duplicating it', async () => {
  const host = runtime(); const api = host.bind(frame('reordered-listener'));
  const order = [];
  const listener = () => order.push('moved');
  const old = api.eventOn('reordered-listener', listener);
  api.eventOn('reordered-listener', () => order.push('other'));
  api.eventMakeFirst('reordered-listener', listener);
  old.stop();
  await api.eventEmit('reordered-listener');
  assert.deepEqual(order, ['moved', 'other']);
});

test('a throwing one-shot listener still releases its registration', async () => {
  const host = runtime(); const api = host.bind(frame('throwing-once'));
  let calls = 0;
  const listener = () => { if (++calls === 1) throw new Error('first call'); };
  const expired = api.eventOnce('throwing-once', listener);
  await api.eventEmit('throwing-once');
  const current = api.eventOn('throwing-once', listener);
  expired.stop();
  await api.eventEmit('throwing-once');
  assert.equal(calls, 2);
  current.stop();
});

test('global initialization shares the actual library and exposes a live iframe getter', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const host = runtime(); host.initializeScripts({}, {}, assert.fail, assert.fail, lodash);
  host.bindGlobalMessages(() => [{ stat_data: { hp: 1 } }]);
  const producer = host.bind(frame('producer'));
  const consumer = frame('consumer'); const api = host.bind(consumer);
  let ready = false;
  const waiting = api.waitGlobalInitialized('Library').then(() => { ready = true; });
  await Promise.resolve(); assert.equal(ready, false); assert.equal('Library' in consumer, false);
  const library = { compute: value => value + 1 };
  producer.initializeGlobal('Library', library);
  await waiting; assert.equal(consumer.Library, library); assert.equal(consumer.Library.compute(2), 3);
  const replacement = { version: 2 }; producer.initializeGlobal('Library', replacement);
  assert.equal(consumer.Library, replacement);
  producer.initializeGlobal('Mvu', library);
  await api.waitGlobalInitialized('Mvu'); assert.equal(consumer.Mvu, library);
  const removed = frame('removed'); const removedApi = host.bind(removed);
  void removedApi.waitGlobalInitialized('Later'); removed.dispatchEvent(new Event('pagehide'));
  producer.initializeGlobal('Later', library); await Promise.resolve();
  assert.equal('Later' in removed, false);
});

test('generate waits for variable commits and returns a result without sending a chat turn', async () => {
  const host = runtime(); const api = host.bind(frame('a')); const gate = deferred(); const calls = [];
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); return {}; },
    () => gate.promise, 'epoch', error => { throw error; }, async input => input, async (_input,_order,_stopped,dispatch)=>dispatch());
  const order = [];
  api.eventOn(host.iframe_events.GENERATION_STARTED, id => order.push(`started:${id}`));
  api.eventOn('js_generation_before_end', value => { value.message += '!'; order.push('before'); });
  api.eventOn(host.iframe_events.GENERATION_ENDED, text => order.push(text));
  const result = engine.api.generate({ generation_id: 'g', user_input: 'temporary' });
  assert.equal(calls.length, 0); gate.resolve(); await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls.map(call => call.method), ['generate']);
  assert.equal(calls[0].args.user_input, 'temporary');
  engine.onEvent({ type: 'started', generation_id: 'g' });
  engine.onEvent({ type: 'completed', generation_id: 'g', text: 'reply' });
  assert.equal(await result, 'reply!');
  assert.deepEqual(order, ['started:g', 'before', 'reply!']);
  assert.equal(engine.api.stopGenerationById('g'), false);
});

test('stop during the variable barrier prevents native generation and unsupported options fail explicitly', async () => {
  const host = runtime(); const gate = deferred(); const calls = [];
  const engine = host.createGenerations(async method => { calls.push(method); }, () => gate.promise, 'epoch', error => { throw error; }, async input => input, async (_input,_order,_stopped,dispatch)=>dispatch());
  const result = engine.api.generate({ generation_id: 'cancelled' });
  assert.equal(engine.api.stopGenerationById('cancelled'), true);
  gate.resolve(); await assert.rejects(result, /generation_cancelled/);
  assert.deepEqual(calls, []);
  await assert.rejects(engine.api.generate({ generation_id: 'unsupported', custom_api: {} }), /tavern_unsupported/);
  await assert.rejects(engine.api.generate({ generation_id: 'stream', should_stream: 1 }), /tavern_unsupported/);
});

test('stopping local generation preparation settles before its barrier returns', async () => {
  const host = runtime(); const gate = deferred(); const calls = [];
  const engine = host.createGenerations(async method => { calls.push(method); return {}; },
    () => gate.promise, 'epoch', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'local-wait' });
  let settled = false;
  request.catch(() => { settled = true; });
  assert.equal(engine.api.stopGenerationById('local-wait'), true);
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(settled, true);
  assert.equal(engine.api.stopGenerationById('local-wait'), false);
  gate.resolve();
  await assert.rejects(request, /generation_cancelled/);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls, []);
});

test('stopping an in-flight native request settles locally and still cancels Core after acceptance', async () => {
  const host = runtime(); const api = host.bind(frame('late-start')); const accepted = deferred(); const calls = []; const starts = [];
  let runId;
  api.eventOn(host.iframe_events.GENERATION_STARTED, id => starts.push(id));
  const engine = host.createGenerations(async (method, args) => {
    calls.push(method);
    if (method === 'generate') runId = args.run_id;
    if (method === 'stopGeneration') assert.equal(args.run_id, runId);
    return method === 'generate' ? accepted.promise : {};
  }, async () => {}, 'epoch', assert.fail, async input => input,
  async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'in-flight' });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls, ['generate']);
  assert.equal(engine.api.stopGenerationById('in-flight'), true);
  await assert.rejects(request, /generation_cancelled/);
  engine.onEvent({ type: 'history_prepared', generation_id: 'in-flight' });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls, ['generate', 'stopGeneration']);
  accepted.resolve({});
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'started', generation_id: 'in-flight' });
  assert.deepEqual(calls, ['generate', 'stopGeneration']);
  assert.deepEqual(starts, []);
  engine.onEvent({ type: 'failed', generation_id: 'in-flight', code: 'cancelled' });
  assert.equal(engine.api.stopGenerationById('in-flight'), false);
});

test('stopping from a full stream token skips its incremental callback', async () => {
  const host = runtime(); const api = host.bind(frame('stream-stop')); const calls = []; const events = [];
  let engine;
  api.eventOn('js_stream_token_received_fully', () => {
    events.push('full');
    engine.api.stopGenerationById('stream-stop');
  });
  api.eventOn('js_stream_token_received_incrementally', () => events.push('incremental'));
  engine = host.createGenerations(async method => { calls.push(method); return {}; }, async () => {},
    'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch(),
    (text, delta) => ({ committed: Promise.resolve(), incremental: delta, final_text: text }));
  const request = engine.api.generate({ generation_id: 'stream-stop', should_stream: true });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'started', generation_id: 'stream-stop' });
  engine.onEvent({ type: 'delta', generation_id: 'stream-stop', text: 'word' });
  await assert.rejects(request, /generation_cancelled/);
  assert.deepEqual(events, ['full']);
  assert.deepEqual(calls, ['generate', 'stopGeneration']);
  engine.onEvent({ type: 'failed', generation_id: 'stream-stop', code: 'cancelled' });
});

test('preset field overrides are captured before input preparation and leave unsupported dependencies explicit', async () => {
  const host=runtime(), gate=deferred(), calls=[];
  const engine=host.createGenerations(async (method,args)=>{calls.push({method,args});},()=>gate.promise,'e',assert.fail,async input=>input, async (_input,_order,_stopped,dispatch)=>dispatch());
  const options={generation_id:'fields',preset_name:'in_use',max_chat_history:'all',overrides:{
    char_description:'REQUEST',char_personality:'',persona_description:'PERSONA',scenario:'SCENE',dialogue_examples:'',
  }};
  const response=engine.api.generate(options);
  options.overrides.char_description='MUTATED';
  gate.resolve(); await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls[0].args.preparation.overrides.char_description,'REQUEST');
  assert.equal(calls[0].args.input_prepared,true);
  assert.equal('ordered_prompts' in calls[0].args,false);
  engine.onEvent({type:'completed',generation_id:'fields',text:'done'});
  assert.equal(await response,'done');
  await assert.rejects(engine.api.generate({preset_name:'another'}),/named preset/);
  await assert.rejects(engine.api.generate({max_chat_history:NaN}),/tavern_invalid_history_limit/);
  await assert.rejects(engine.api.generate({overrides:{world_info_before:1}}),/tavern_invalid_overrides/);
  await assert.rejects(engine.api.generateRaw({ordered_prompts:[],overrides:{char_description:1}}),/tavern_invalid_overrides/);
});

test('raw generation carries an immutable explicit order through the same lifecycle', async () => {
  const host = runtime(); const gate = deferred(); const calls = [];
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, () => gate.promise, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const options = { generation_id: 'raw', user_input: 'temporary', ordered_prompts: [{ role: 'system', content: 'A' }, 'user_input', { role: 'assistant', content: 'B' }] };
  const result = engine.api.generateRaw(options);
  options.ordered_prompts[0].content = 'changed'; options.user_input = 'changed';
  gate.resolve(); await new Promise(resolve => setImmediate(resolve));
  assert.equal(calls[0].method, 'generate'); assert.equal(calls[0].args.user_input, 'temporary');
  assert.equal(calls[0].args.ordered_prompts[0].content, 'A');
  engine.onEvent({ type: 'started', generation_id: 'raw' });
  engine.onEvent({ type: 'completed', generation_id: 'raw', text: 'raw reply' });
  assert.equal(await result, 'raw reply');
  const defaultResponse = engine.api.generateRaw({ generation_id: 'default', overrides: {char_description:'OVERRIDE'} });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual([...calls[1].args.ordered_prompts], ['world_info_before','persona_description','char_description','char_personality','scenario','world_info_after','dialogue_examples','chat_history','user_input']);
  assert.deepEqual([...host.builtin_prompt_default_order], [...calls[1].args.ordered_prompts]);
  assert.equal(calls[1].args.preparation.overrides.char_description, 'OVERRIDE');
  engine.onEvent({type:'completed',generation_id:'default',text:'default reply'});
  assert.equal(await defaultResponse, 'default reply');
  await assert.rejects(engine.api.generateRaw({ordered_prompts:null}), /must be an array/);
});

test('preset history options keep empty overrides and numeric limits in the native request', async () => {
  const host=runtime(), gate=deferred(), calls=[];
  const engine=host.createGenerations(async (method,args)=>{calls.push({method,args});},()=>gate.promise,'e',assert.fail,async input=>input, async (_input,_order,_stopped,dispatch)=>dispatch());
  const options={generation_id:'history-options',max_chat_history:0,overrides:{chat_history:{prompts:[],with_depth_entries:false,author_note:''}}};
  const response=engine.api.generate(options);
  options.overrides.chat_history.prompts.push({role:'system',content:'MUTATED'});
  gate.resolve(); await new Promise(resolve=>setImmediate(resolve));
  assert.equal(calls[0].args.preparation.max_chat_history,0);
  assert.equal(calls[0].args.preparation.overrides.chat_history.prompts.length,0);
  engine.onEvent({type:'completed',generation_id:'history-options',text:'done'});
  assert.equal(await response,'done');
});

test('stopping an awaited prompt listener cancels Core and prevents its late reply', async () => {
  const host = runtime(); const api = host.bind(frame('prompt')); const gate = deferred(); const calls = [];
  api.eventOn(host.tavern_events.GENERATE_AFTER_DATA, async () => { await gate.promise; });
  const engine = host.createGenerations(async method => { calls.push(method); }, async () => {}, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({generation_id:'waiting',ordered_prompts:[],user_input:'input'});
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({type:'prompt',generation_id:'waiting',request_id:'old',data:{prompt:[]}});
  assert.equal(engine.api.stopGenerationById('waiting'), true);
  engine.onEvent({type:'failed',generation_id:'waiting',code:'cancelled',message:'localized cancellation'});
  await assert.rejects(request, /generation_cancelled/);
  gate.resolve(); await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls, ['generate','stopGeneration']);
});

test('helper generation returns the prompt listener rewrite through the shared callback', async () => {
  const host = runtime(); const api = host.bind(frame('shared-prompt')); const calls = [];
  api.eventOn(host.tavern_events.GENERATE_AFTER_DATA, data => { data.prompt[0].content += '!'; });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'shared', ordered_prompts: [{ role: 'system', content: 'S' }], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'shared', request_id: 'rq', data: { prompt: [{ role: 'system', content: 'S' }] } });
  await new Promise(resolve => setImmediate(resolve));
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.equal(completion.args.epoch, 'e');
  assert.equal(completion.args.generation_id, 'shared');
  assert.equal(completion.args.request_id, 'rq');
  assert.equal(completion.args.data.prompt[0].content, 'S!');
  engine.onEvent({ type: 'completed', generation_id: 'shared', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('prompt callback keeps source identity with reordered same-role message objects', async () => {
  const host = runtime(); const api = host.bind(frame('reorder')); const calls = [];
  api.eventOn(host.tavern_events.GENERATE_AFTER_DATA, data => { data.prompt.reverse(); });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); return {}; },
    async () => {}, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'reorder' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'reorder', request_id: 'rq',
    data: { prompt: [{ role: 'user', content: 'A' }, { role: 'user', content: 'B' }] } });
  await new Promise(resolve => setImmediate(resolve));
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.deepEqual(completion.args.data.prompt.map(message => message.content), ['B', 'A']);
  assert.deepEqual(completion.args.data.source_indices, [1, 0]);
  engine.onEvent({ type: 'completed', generation_id: 'reorder', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('prompt callback keeps source identity when a listener clones and edits messages', async () => {
  const host = runtime(); const api = host.bind(frame('clone')); const calls = [];
  api.eventOn(host.tavern_events.GENERATE_AFTER_DATA, data => {
    data.prompt = JSON.parse(JSON.stringify(data.prompt)).reverse();
    data.prompt[0].content += '|edited';
  });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); return {}; },
    async () => {}, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'clone' });
  await new Promise(resolve => setImmediate(resolve));
  const originalPrompt = [{ role: 'user', content: 'A' }, { role: 'user', content: 'B' }];
  engine.onEvent({ type: 'prompt', generation_id: 'clone', request_id: 'rq',
    data: { prompt: originalPrompt } });
  await new Promise(resolve => setImmediate(resolve));
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.deepEqual(completion.args.data.prompt.map(message => message.content), ['B|edited', 'A']);
  assert.deepEqual(completion.args.data.source_indices, [1, 0]);
  assert.deepEqual(Object.keys(completion.args.data.prompt[0]).sort(), ['content', 'role']);
  assert.deepEqual(originalPrompt.map(message => Object.keys(message).sort()),
    [['content', 'role'], ['content', 'role']]);
  engine.onEvent({ type: 'completed', generation_id: 'clone', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('the shared prompt callback exposes real request settings and returns listener changes', async () => {
  const host = runtime(); const api = host.bind(frame('settings')); const calls = []; const seen = [];
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => {
    seen.push({ model: data.model, stream: data.stream, temperature: data.temperature, top_p: data.top_p,
      max_tokens: data.max_tokens, messages: data.messages.map(message => message.content) });
    data.temperature = 0.3;
    data.messages[0].content += '|filtered';
  });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'settings', ordered_prompts: [{ role: 'system', content: 'S' }], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'settings', request_id: 'rq', data: { prompt: [{ role: 'system', content: 'S' }] },
    settings: { model: 'ke-model', stream: true, sampling: { temperature: 0.8, top_p: null, frequency_penalty: null, presence_penalty: null, max_tokens: 512 } } });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(seen, [{ model: 'ke-model', stream: true, temperature: 0.8, top_p: null, max_tokens: 512, messages: ['S'] }]);
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.equal(completion.args.data.prompt[0].content, 'S|filtered');
  assert.equal(completion.args.data.sampling.temperature, 0.3);
  assert.equal(completion.args.data.sampling.max_tokens, 512);
  assert.equal(completion.args.data.sampling.top_p, null);
  engine.onEvent({ type: 'completed', generation_id: 'settings', text: 'ok' });
  assert.equal(await request, 'ok');
  await assert.rejects(engine.api.generateRaw({ ordered_prompts: [], sampling: {} }), /tavern_unsupported/);
});

test('a non-finite prompt sampling override fails before JSON can turn it into null', async () => {
  const host = runtime(); const api = host.bind(frame('non-finite-sampling')); const calls = [];
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => { data.max_tokens = Infinity; });
  const engine = host.createGenerations(async (method, args) => {
    calls.push({ method, args: JSON.parse(JSON.stringify(args)) }); return {};
  }, async () => {}, 'e', assert.fail, async input => input,
  async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'non-finite' });
  const rejected = assert.rejects(request, /tavern_invalid_prompt_sampling/);
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'non-finite', request_id: 'rq',
    data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {} } });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls.map(call => call.method), ['generate', 'stopGeneration']);
  await rejected;
});

test('prompt settings changed while variable flush waits are checked before reply', async () => {
  const host = runtime(); const api = host.bind(frame('late-sampling')); const calls = [];
  const gate = deferred(); let pendingSettings; let holdFlush = false;
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => {
    pendingSettings = data; holdFlush = true;
  });
  const engine = host.createGenerations(async (method, args) => {
    calls.push({ method, args: JSON.parse(JSON.stringify(args)) }); return {};
  }, () => holdFlush ? gate.promise : Promise.resolve(), 'e', assert.fail, async input => input,
  async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generate({ generation_id: 'late-sampling' });
  const rejected = assert.rejects(request, /tavern_invalid_prompt_sampling/);
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'late-sampling', request_id: 'rq',
    data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {} } });
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(pendingSettings);
  assert.deepEqual(calls.map(call => call.method), ['generate']);
  pendingSettings.max_tokens = Infinity;
  gate.resolve();
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls.map(call => call.method), ['generate', 'stopGeneration']);
  await rejected;
});

test('an unsupported chat completion setting fails the callback instead of being ignored', async () => {
  const host = runtime(); const api = host.bind(frame('unsupported-setting')); const calls = [];
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => { data.top_k = 40; });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'unsupported', ordered_prompts: [], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'unsupported', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {} } });
  await assert.rejects(request, /tavern_unsupported: chat completion setting top_k/);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls.map(call => call.method), ['generate', 'stopGeneration']);
});

test('the shared prompt callback projects the resolved tools and returns the kept set', async () => {
  const host = runtime(); const api = host.bind(frame('tools')); const calls = []; const seen = [];
  const tool = name => ({ type: 'function', function: { name, description: '', parameters: {} } });
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => {
    seen.push(data.tools.map(entry => entry.function.name));
    data.tools = data.tools.slice(1);
  });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'tools', ordered_prompts: [], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'tools', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {}, tools: [tool('echo'), tool('other')] } });
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(seen, [['echo', 'other']]);
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.deepEqual(completion.args.data.tools.map(entry => entry.function.name), ['other']);
  engine.onEvent({ type: 'completed', generation_id: 'tools', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('a request without resolved tools projects an empty set, not a missing one', async () => {
  const host = runtime(); const api = host.bind(frame('no-tools')); const calls = []; const seen = [];
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => { seen.push(data.tools); });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'no-tools', ordered_prompts: [], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'no-tools', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {} } });
  await new Promise(resolve => setImmediate(resolve));
  // The projection runs inside the bundled realm, so assertions stay on
  // primitives instead of comparing arrays across realms.
  assert.equal(seen.length, 1);
  assert.equal(Array.isArray(seen[0]), true);
  assert.equal(seen[0].length, 0);
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.equal(Array.isArray(completion.args.data.tools), true);
  assert.equal(completion.args.data.tools.length, 0);
  engine.onEvent({ type: 'completed', generation_id: 'no-tools', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('a tool_choice Core cannot honour fails the callback instead of being ignored', async () => {
  const host = runtime(); const api = host.bind(frame('tool-choice')); const calls = [];
  api.eventOn(host.tavern_events.CHAT_COMPLETION_SETTINGS_READY, data => { data.tool_choice = 'auto'; });
  const engine = host.createGenerations(async (method, args) => { calls.push({ method, args }); }, async () => {}, 'e', assert.fail,
    async input => input, async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({ generation_id: 'tool-choice', ordered_prompts: [], user_input: 'x' });
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({ type: 'prompt', generation_id: 'tool-choice', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] },
    settings: { model: 'ke-model', stream: true, sampling: {} } });
  await assert.rejects(request, /tavern_unsupported: chat completion setting tool_choice/);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(calls.map(call => call.method), ['generate', 'stopGeneration']);
});

test('trigger hands its native prompt to the shared listeners and answers with the native identity', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const seen = [];
  eventSource.on('generate_after_data', data => { data.prompt[0].content = `${data.prompt[0].content}|demacro`; seen.push(data.prompt[0].content); });
  const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; }, async () => {}, 'epoch',
    async id => calls.push({ method: 'refresh', args: id }), assert.fail,
    async (_input, _order, _stopped, dispatch) => { await dispatch({ transcript: 'identity' }); });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  const trigger = calls.find(call => call.method === 'trigger');
  assert.equal(trigger.args.trigger_id.length > 0, true);
  slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native-1', request_id: 'req-1',
    data: { prompt: [{ role: 'system', content: 'A' }] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.deepEqual(seen, ['A|demacro']);
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.equal(completion.args.epoch, 'epoch');
  assert.equal(completion.args.generation_id, 'native-1');
  assert.equal(completion.args.request_id, 'req-1');
  assert.equal(completion.args.data.prompt[0].content, 'A|demacro');
  // The awaited command still waits for the real native terminal, not for the callback.
  slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, assistant_message_id: 'assistant' });
  assert.equal(await pending, '');
  // The task renders its own message while it still owns the refresh guard, then
  // reads the snapshot once more as an ordinary refresh, and then owns nothing:
  // a prompt callback cannot leave a trigger registered.
  assert.deepEqual(calls.filter(call => call.method === 'refresh').map(call => call.args), ['assistant', undefined]);
  assert.equal(slash.activeTriggers(), 0);
  // A prompt arriving after the terminal no longer owns any wait.
  slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'late', request_id: 'late', data: { prompt: [] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(calls.filter(call => call.method === 'completePrompt').length, 1);
});

test('an unexpanded native prompt is still answered so Core refuses the placeholder', async () => {
  const runtimeApi = runtime(); const { createSlash, eventSource } = runtimeApi;
  const calls = []; const reported = [];
  runtimeApi.testWindow.addEventListener('error', event => reported.push(String(event.error)));
  eventSource.on('generate_after_data', () => { throw new Error('tavern_unsupported: message variable macro'); });
  const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; }, async () => {}, 'epoch',
    async () => {}, error => reported.push(String(error)), async (_input, _order, _stopped, dispatch) => { await dispatch({}); });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  const trigger = calls.find(call => call.method === 'trigger');
  slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native-2', request_id: 'req-2',
    data: { prompt: [{ role: 'system', content: '{{format_message_variable::stat_data}}' }] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  // A throwing listener is reported, not fatal: Core owns the final validation
  // and rejects the request instead of sending the literal placeholder.
  assert.equal(reported.length, 1);
  const completion = calls.find(call => call.method === 'completePrompt');
  assert.equal(completion.args.data.prompt[0].content, '{{format_message_variable::stat_data}}');
  assert.equal(calls.filter(call => call.method === 'cancelTrigger').length, 0);
  slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, code: 'tavern_unsupported', message: 'unsupported' });
  await assert.rejects(pending, /tavern_unsupported: unsupported/);
});

test('a failed web barrier releases the parked native trigger by cancelling it', async () => {
  const { createSlash } = runtime();
  const calls = []; let failing = false;
  const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; },
    async () => { if (failing) throw new Error('tavern_flush_failed'); }, 'epoch', async () => {}, assert.fail,
    async (_input, _order, _stopped, dispatch) => { await dispatch({}); failing = true; });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  const trigger = calls.find(call => call.method === 'trigger');
  slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native-4', request_id: 'req-4',
    data: { prompt: [{ role: 'system', content: 'A' }] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
  assert.equal(calls.find(call => call.method === 'cancelTrigger').args.generation_id, 'native-4');
  slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, code: 'generation_cancelled', message: 'cancelled' });
  await assert.rejects(pending, /tavern_flush_failed/);
});

test('a rejected or declined trigger cancellation settles the waiting slash command', async () => {
  for (const mode of ['rejected', 'declined']) {
    const { createSlash } = runtime();
    const calls = []; const reported = []; let failing = false;
    const slash = createSlash(async (method, args) => {
      calls.push({ method, args });
      if (method === 'cancelTrigger') {
        if (mode === 'rejected') throw new Error('cancel_bridge_failed');
        return { cancelled: false };
      }
      return {};
    }, async () => { if (failing) throw new Error('tavern_flush_failed'); }, 'epoch', async () => {},
    error => reported.push(error.message), async (_input, _order, _stopped, dispatch) => {
      await dispatch({}); failing = true;
    });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native-5', request_id: 'req-5',
      data: { prompt: [{ role: 'system', content: 'A' }] } });
    let timeout;
    try {
      await assert.rejects(Promise.race([pending, new Promise((_, reject) => {
        timeout = setTimeout(() => reject(new Error('trigger_still_waiting')), 50);
      })]), /tavern_flush_failed/);
      assert.deepEqual(reported, mode === 'rejected' ? ['cancel_bridge_failed'] : []);
      assert.equal(slash.activeTriggers(), 0);
    } finally {
      clearTimeout(timeout);
      slash.disconnect(new Error('cleanup'));
    }
  }
});

test('unknown triggers and disconnected hosts never answer a native prompt wait', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = [];
  eventSource.on('generate_after_data', () => assert.fail('unowned prompt must not reach listeners'));
  const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; }, async () => {}, 'epoch',
    async () => {}, assert.fail, async (_input, _order, _stopped, dispatch) => { await dispatch({}); });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  slash.onEvent({ type: 'prompt', trigger_id: 'foreign', generation_id: 'native-3', request_id: 'req-3', data: { prompt: [] } });
  slash.disconnect(new Error('tavern_disconnected'));
  await assert.rejects(pending, /tavern_disconnected/);
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.deepEqual(calls.map(call => call.method), ['trigger']);
});

test('message batches share the variable queue and keep later optimistic writes', async () => {
  const { createRequire } = await import('node:module');
  const require = createRequire(import.meta.url);
  const lodash = require('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const calls = [];
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: 'r0', epoch: 'e' };
  const snapshot = { epoch: 'e', transcript: 't0',
    variables: { 'message:m': { version, variables_json: '{"hp":0}' } },
    messages: [{ id: 'm', text: 'original', role: 'assistant', name: 'Character', status: 'complete', is_hidden: false,
      swipe_id: 0, swipe_ids: ['m'], swipes: ['original'], swipes_data: [{}], extra: {} }] };
  const send = async (method, args) => {
    calls.push({ method, args: structuredClone(args) });
    if (method === 'replaceVariables') {
      assert.equal(args.expected.revision, 'r1');
      return { version: { ...version, revision: 'r2' } };
    }
    const first = calls.length === 1;
    assert.equal(args.expected_transcript, first ? 't0' : 't1');
    return { transcript: first ? 't1' : 't2', updated_variables: first ? { m: { version: { ...version, revision: 'r1' } } } : {} };
  };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, send, assert.fail, lodash);
  const api = host.createMessages(snapshot, vars, send, async () => {}, lodash);
  const first = api.setChatMessages([{ message_id: 0, message: 'first', data: { hp: 1 } }], { refresh: 'none' });
  assert.equal(api.getChatMessages(0)[0].data.hp, 1);
  vars.api.replaceVariables({ hp: 2 }, { type: 'message', message_id: 0 });
  const second = api.setChatMessages([{ message_id: -1, message: 'second' }], { refresh: 'none' });
  await Promise.all([first, second]); await vars.flush();
  assert.equal(api.getChatMessages('0-{{lastMessageId}}')[0].message, 'second');
  assert.equal(api.getChatMessages(-1)[0].data.hp, 2);
  assert.equal(calls[0].args.changes[0].text, 'first');
  assert.equal(JSON.parse(calls[0].args.changes[0].variables.variables_json).hp, 1);
  await assert.rejects(api.setChatMessages([{ message_id: 0, message: 'invalid', data: [] }]), /tavern_variables_must_be_object/);
  assert.equal(api.getChatMessages(0)[0].message, 'second');
  await assert.rejects(api.setChatMessages([{ message_id: 0, message: 'unintended' }],
    { refresh: 'none', insert_at: 0 }), /tavern_unsupported: setChatMessages\.insert_at/);
  assert.equal(api.getChatMessages(0)[0].message, 'second');
  assert.equal(calls.length, 3);
});

test('oversized message batches reject before changing state or poisoning the queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const message = { id: 'm', text: 'original', role: 'assistant', swipe_id: 0, swipe_ids: ['m'], swipes: ['original'] };
  const other = { id: 'n', text: 'other', role: 'assistant', swipe_id: 0, swipe_ids: ['n'], swipes: ['other'] };
  const snapshot = { epoch: 'e', transcript: 't0', messages: [message, other] };
  const calls = []; const errors = [];
  const send = async (method, args) => {
    calls.push(method);
    if (Buffer.byteLength(JSON.stringify(args.changes ?? args.messages)) > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    return method === 'setMessages'
      ? { transcript: 't1', updated_variables: {} }
      : { transcript: 't2', messages: [{ id: 'new', text: 'created', role: 'user' }], variables: {} };
  };
  const variables = createTavernVariables({}, snapshot.messages, send, error => errors.push(error), lodash);
  const api = runtime().createMessages(snapshot, variables, send, async () => {}, lodash);
  const oversized = '界'.repeat(4 * 1024 * 1024);
  await assert.rejects(api.setChatMessages([{ message_id: 0, message: oversized }], { refresh: 'none' }),
    /prompt_expansion_limit/);
  assert.equal(message.text, 'original');
  const half = '界'.repeat(2 * 1024 * 1024);
  await assert.rejects(api.setChatMessages([
    { message_id: 0, message: half }, { message_id: 1, message: half },
  ], { refresh: 'none' }), /prompt_expansion_limit/);
  assert.equal(message.text, 'original');
  assert.equal(other.text, 'other');
  assert.equal(calls.length, 0);
  await api.setChatMessages([{ message_id: 0, message: 'edited' }], { refresh: 'none' });
  await assert.rejects(api.createChatMessages([{ role: 'user', message: oversized }], { refresh: 'none' }),
    /prompt_expansion_limit/);
  assert.equal(snapshot.messages.length, 2);
  assert.deepEqual(calls, ['setMessages']);
  await api.createChatMessages([{ role: 'user', message: 'created' }], { refresh: 'none' });
  await variables.flush();
  assert.deepEqual(calls, ['setMessages', 'createMessages']);
  assert.deepEqual(errors, []);
});

test('message batch size preflight reserves room for a pending variable revision', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: '', epoch: 'e' };
  const message = { id: 'm', text: 'original', role: 'assistant', swipe_id: 0, swipe_ids: ['m'], swipes: ['original'] };
  const snapshot = { epoch: 'e', transcript: 't0', messages: [message] };
  const calls = []; const errors = [];
  const started = deferred(); const release = deferred();
  const send = async (_method, args) => {
    calls.push(structuredClone(args.changes));
    if (calls.length === 1) { started.resolve(); await release.promise; }
    if (Buffer.byteLength(JSON.stringify(args.changes)) > 10 * 1024 * 1024) throw new Error('prompt_expansion_limit');
    return { transcript: `t${calls.length}`, updated_variables: { m: { version: {
      ...args.changes[0].variables.expected, revision: '00000000-0000-0000-0000-000000000001',
    } } } };
  };
  const variables = createTavernVariables({ 'message:m': { version, variables_json: '{}' } }, snapshot.messages,
    send, error => errors.push(error), lodash);
  const api = runtime().createMessages(snapshot, variables, send, async () => {}, lodash);
  const first = api.setChatMessages([{ message_id: 0, data: { hp: 1 } }], { refresh: 'none' });
  await started.promise;
  const baseline = structuredClone(calls[0]);
  baseline[0].variables.variables_json = '{"blob":""}';
  const remaining = 10 * 1024 * 1024 - Buffer.byteLength(JSON.stringify(baseline)) - 10;
  const second = api.setChatMessages([{ message_id: 0, data: { blob: 'x'.repeat(remaining) } }], { refresh: 'none' });
  release.resolve();
  await first;
  await assert.rejects(second, /prompt_expansion_limit/);
  assert.equal(calls.length, 1);
  assert.equal(variables.api.getVariables({ type: 'message', message_id: 0 }).hp, 1);
  await api.setChatMessages([{ message_id: 0, data: { hp: 2 } }], { refresh: 'none' });
  assert.equal(calls.length, 2);
  assert.deepEqual(errors, []);
});

test('message edits validate captured fields before changing the transcript', async () => {
  const host = runtime();
  const message = { id: 'm', text: 'original', role: 'assistant' };
  const snapshot = { epoch: 'e', transcript: 't', messages: [message] };
  const calls = [];
  const variables = { ensureReady() {}, enqueue: work => work() };
  const api = host.createMessages(snapshot, variables, async (method, args) => {
    calls.push({ method, args });
    return { transcript: 'next', updated_variables: {} };
  }, async () => {}, {});
  let textReads = 0;
  const changingText = { message_id: 0 };
  Object.defineProperty(changingText, 'message', {
    enumerable: true, get: () => ++textReads <= 2 ? 'valid' : 42,
  });
  await api.setChatMessages([changingText], { refresh: 'none' });
  assert.equal(textReads, 1);
  assert.equal(message.text, 'valid');
  assert.equal(calls[0].args.changes[0].text, 'valid');

  await assert.rejects(api.setChatMessages([{ message_id: 0, message: 42 }], { refresh: 'none' }),
    /tavern_message_must_be_string/);
  assert.equal(message.text, 'valid');
  assert.equal(calls.length, 1);

  let idReads = 0;
  const changingId = { message: 'edited' };
  Object.defineProperty(changingId, 'message_id', {
    enumerable: true, get: () => ++idReads === 1 ? 0 : 99,
  });
  await api.setChatMessages([changingId], { refresh: 'none' });
  assert.equal(idReads, 2);
  assert.equal(message.text, 'edited');
  assert.equal(calls.length, 2);
  assert.equal(calls[1].args.changes[0].id, 'm');
});

test('message save refresh skips a floor replaced by a concurrent transcript snapshot', async () => {
  const host = runtime();
  const floor = (id, text) => ({ id, text, role: 'assistant', name: 'Character', status: 'complete', is_hidden: false,
    swipe_id: 0, swipe_ids: [id], swipes: [text], swipes_data: [{}], extra: {} });
  const snapshot = { epoch: 'e', transcript: 't0', messages: [floor('old', 'original')] };
  const refreshed = [];
  let api;
  const variables = {
    ensureReady() {},
    async enqueue(work) {
      await work();
      api.replaceSnapshot({ epoch: 'e', transcript: 'newer', messages: [floor('replacement', 'new text')] });
    },
  };
  api = host.createMessages(snapshot, variables,
    async () => ({ transcript: 'saved', updated_variables: {} }),
    async (indices, mode) => refreshed.push({ ids: Array.from(indices, index => snapshot.messages[index]?.id), mode }), {});
  await api.setChatMessages([{ message_id: 0, message: 'edited' }]);
  assert.deepEqual(refreshed, [{ ids: [], mode: 'affected' }]);
  assert.equal(snapshot.messages[0].id, 'replacement');
});

test('message ranges outside the transcript return no floors', () => {
  const snapshot = { transcript: 't', messages: Array.from({ length: 3 }, (_, index) => ({
    id: `m${index}`, text: `message ${index}`, role: 'assistant', name: 'Character',
    is_hidden: false, swipe_id: 0, swipe_ids: [`m${index}`], swipes: [`message ${index}`], extra: {},
  })) };
  const variables = { ensureReady() {}, api: { getVariables: () => ({}) }, mutableMessageVariables: () => ({}) };
  const api = runtime().createMessages(snapshot, variables, assert.fail, assert.fail, { cloneDeep: structuredClone });
  assert.equal(api.getChatMessages(4).length, 0);
  assert.equal(api.getChatMessages('4-5').length, 0);
  assert.equal(api.getChatMessages(-4).length, 0);
  assert.equal(api.getChatMessages('-5--4').length, 0);
  assert.deepEqual(Array.from(api.getChatMessages('1-5'), message => message.message_id), [1, 2]);
});

test('message query rejects invalid filters instead of returning a different shape', () => {
  const message = { id: 'm', text: 'answer', role: 'assistant', name: 'C', is_hidden: false,
    swipe_id: 0, swipe_ids: ['m'], swipes: ['answer'], extra: {} };
  const snapshot = { transcript: 't', messages: [message] };
  const variables = { ensureReady() {}, api: { getVariables: () => ({}) }, mutableMessageVariables: () => ({}) };
  const api = runtime().createMessages(snapshot, variables, assert.fail, assert.fail, { cloneDeep: structuredClone });
  assert.throws(() => api.getChatMessages(0, { hide_state: 'unknown' }), /tavern_invalid_message_query/);
  assert.throws(() => api.getChatMessages(0, { role: 'character' }), /tavern_invalid_message_query/);
  assert.throws(() => api.getChatMessages(0, { include_swipes: 'false' }), /tavern_invalid_message_query/);
  assert.equal(api.getChatMessages(0, { hide_state: 'unhidden', include_swipes: false })[0].message, 'answer');
  assert.equal(api.getChatMessages(0, { hide_state: 'hidden' }).length, 0);
});

test('native transcript refresh updates synchronous floors and the next write revision', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime();
  const message = (id, text) => ({ id, text, role: 'assistant', name: 'C', status: 'complete', is_hidden: false,
    swipe_id: 0, swipe_ids: [id], swipes: [text], swipes_data: [{}], extra: {} });
  const slot = (id, count) => ({ version: { scope: { type: 'message', message_id: id }, owner: `message:${id}`, revision: `r${count}`, epoch: 'e' }, variables_json: JSON.stringify({ count }) });
  const original = { epoch: 'e', transcript: 'before', messages: [message('m0', 'first')], variables: { 'message:m0': slot('m0', 0) } };
  const vars = globalThis.createTavernVariables(original.variables, original.messages, () => {}, assert.fail, lodash);
  let sent;
  const api = host.createMessages(original, vars, async (method, args) => { sent = { method, args }; return { transcript: 'written', updated_variables: {} }; }, async () => {}, lodash);
  const incoming = { epoch: 'e', transcript: 'after-native', messages: [message('m0', 'first'), message('m1', 'native reply')], variables: { 'message:m0': slot('m0', 0), 'message:m1': slot('m1', 1) } };
  await vars.flush(); vars.replaceSnapshots(incoming.variables); api.replaceSnapshot(incoming);
  assert.equal(api.getChatMessages(-1)[0].message, 'native reply');
  assert.equal(vars.api.getVariables({ type: 'message', message_id: 1 }).count, 1);
  await api.setChatMessages([{ message_id: -1, message: 'edited reply' }], { refresh: 'none' });
  assert.equal(sent.args.expected_transcript, 'after-native');
  assert.equal(sent.args.changes[0].id, 'm1');
  assert.throws(() => api.replaceSnapshot({ ...incoming, epoch: 'restored' }), /epoch changed/);
});

test('created floors merge after persistence without overwriting later writes and emit before rendering', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const gate = deferred(); const events = []; const calls = [];
  const version = id => ({ owner: `message:${id}`, scope: { type: 'message', message_id: id }, revision: 'r0', epoch: 'e' });
  const floor = (id, role, text) => ({ id, role, text, name: role, status: 'complete', is_hidden: false,
    swipe_id: 0, swipe_ids: [id], swipes: [text], swipes_data: [{}], extra: {} });
  const snapshot = { epoch: 'e', transcript: 't0', messages: [floor('old', 'assistant', 'original')],
    variables: { 'message:old': { version: version('old'), variables_json: '{"score":0}' } } };
  const send = async (method, args) => {
    calls.push({method, args: structuredClone(args)});
    if (method === 'createMessages') {
      await gate.promise;
      return { transcript: 't1', messages: [floor('new', 'user', args.messages[0].message)],
        variables: { 'message:new': { version: version('new'), variables_json: JSON.stringify(args.messages[0].data) } } };
    }
    if (method === 'replaceVariables') return { version: { ...args.expected, revision: 'r1' } };
    assert.equal(args.expected_transcript, 't1');
    return { transcript: 't2', updated_variables: {} };
  };
  const vars = createTavernVariables(snapshot.variables, snapshot.messages, send, error => { throw error; }, lodash);
  let api;
  host.eventSource.on('message_sent', async (index, source) => {
    events.push(['sent', index, source]);
    assert.equal(api.getChatMessages(index)[0].data.score, 1);
    await Promise.resolve();
  });
  api = host.createMessages(snapshot, vars, send, async (indices, mode) => { events.push(['render', [...indices], mode]); }, lodash);
  const input = [{ role: 'user', message: 'new input', data: { score: 1 } }];
  const created = api.createChatMessages(input);
  input[0].data.score = 999;
  vars.api.replaceVariables({ score: 9 }, { type: 'message', message_id: 0 });
  const edited = api.setChatMessages([{ message_id: 0, message: 'later edit' }], {refresh:'none'});
  assert.equal(api.getChatMessages(0)[0].data.score, 9);
  gate.resolve(); await Promise.all([created, edited]); await vars.flush();
  assert.equal(api.getChatMessages(0)[0].message, 'later edit');
  assert.equal(api.getChatMessages(0)[0].data.score, 9);
  assert.equal(api.getChatMessages(-1)[0].data.score, 1);
  assert.deepEqual(events.filter(e => e[0] === 'sent' || e[2] === 'affected'), [['sent',1,'extension'],['render',[1],'affected']]);
  assert.deepEqual(calls.map(c => c.method), ['createMessages','replaceVariables','setMessages']);
  const count = calls.length;
  await assert.rejects(api.createChatMessages([{role:'assistant',message:'bad',data:[]}]), /variables_must_be_object/);
  await assert.rejects(api.createChatMessages([{role:'assistant',message:'bad',extra:{}}]), /unsupported/);
  await assert.rejects(api.createChatMessages([], {insert_before:0}), /insertion position/);
  assert.equal(calls.length, count);
  assert.equal(api.getChatMessages(0)[0].data.score, 9);
});

test('createChatMessages validates serialized fields before using the shared queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const calls = []; const errors = [];
  const send = async (_method, args) => {
    calls.push(args);
    if (Array.isArray(args.messages[0].data)) throw new Error('tavern_unsupported: message data must be an object');
    return { transcript: 'next', messages: [{ id: `new-${calls.length}`, role: 'user', text: 'valid' }], variables: {} };
  };
  const variables = createTavernVariables({}, [], send, error => errors.push(error), lodash);
  const messages = host.createMessages({ epoch: 'e', transcript: 'before', messages: [] }, variables,
    send, async () => {}, lodash);
  for (const transformed of [
    { toJSON: () => ['not', 'an', 'object'] },
    { toJSON: () => null },
  ]) {
    await assert.rejects(messages.createChatMessages([{ role: 'user', message: 'invalid', data: transformed }],
      { refresh: 'none' }), /tavern_variables_must_be_object/);
  }
  let messageReads = 0;
  const changingMessage = { role: 'user' };
  Object.defineProperty(changingMessage, 'message', {
    enumerable: true, get: () => ++messageReads === 1 ? 'valid' : 42,
  });
  await assert.rejects(messages.createChatMessages([changingMessage], { refresh: 'none' }),
    /tavern_invalid_message_creation/);
  let roleReads = 0;
  const changingRole = { message: 'valid' };
  Object.defineProperty(changingRole, 'role', {
    enumerable: true, get: () => ++roleReads === 1 ? 'user' : 'tool',
  });
  await assert.rejects(messages.createChatMessages([changingRole], { refresh: 'none' }),
    /tavern_invalid_message_creation/);
  assert.equal(calls.length, 0);
  assert.equal(errors.length, 0);
  let dataReads = 0;
  const changingData = { role: 'user', message: 'valid' };
  Object.defineProperty(changingData, 'data', {
    enumerable: true, get: () => ++dataReads === 1 ? { score: 2 } : [],
  });
  await messages.createChatMessages([changingData], { refresh: 'none' });
  assert.equal(dataReads, 1);
  assert.equal(calls[0].messages[0].data.score, 2);
  await messages.createChatMessages([{ role: 'user', message: 'valid', data: { score: 1 } }],
    { refresh: 'none' });
  await variables.flush();
  assert.equal(calls.length, 2);
});

test('createChatMessages rejects a conflicting insertion position instead of appending', async () => {
  const snapshot = { epoch: 'e', transcript: 't', messages: [] };
  const sent = [];
  const variables = { ensureReady() {}, enqueue: async work => work(), appendSnapshots() {} };
  const api = runtime().createMessages(snapshot, variables, async (_method, args) => {
    sent.push(args);
    return { transcript: 't', messages: [], variables: {} };
  }, async () => {}, { isPlainObject: value => !!value && typeof value === 'object' && !Array.isArray(value) });
  await assert.rejects(api.createChatMessages([{ role: 'user', message: 'first' }],
    { insert_at: 'end', insert_before: 0 }), /insertion position/);
  assert.equal(sent.length, 0);
});

test('created messages finish each event and render before dispatching the next', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const gate = deferred(); const order = [];
  const snapshot = { epoch: 'e', transcript: 't0', messages: [], variables: {} };
  const vars = createTavernVariables({}, snapshot.messages, assert.fail, assert.fail, lodash);
  const api = host.createMessages(snapshot, vars, async () => ({ transcript: 't1', variables: {}, messages: [
    { id: 'user', role: 'user', text: 'U' }, { id: 'assistant', role: 'assistant', text: 'A' },
  ] }), async ([index]) => { order.push(`render:${index}`); }, lodash);
  host.eventSource.on('message_sent', async () => { order.push('sent'); await gate.promise; order.push('sent:done'); });
  host.eventSource.on('message_received', () => order.push('received'));
  const created = api.createChatMessages([{ role: 'user', message: 'U' }, { role: 'assistant', message: 'A' }]);
  await new Promise(resolve => setImmediate(resolve));
  assert.deepEqual(order, ['sent']);
  gate.resolve(); await created;
  assert.deepEqual(order, ['sent', 'sent:done', 'render:0', 'received', 'render:1']);
});

test('created message events stop using indices replaced during an awaited listener', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const gate = deferred(); const events = [];
  const snapshot = { epoch: 'e', transcript: 't0', messages: [], variables: {} };
  const vars = createTavernVariables({}, snapshot.messages, assert.fail, assert.fail, lodash);
  const api = host.createMessages(snapshot, vars, async () => ({ transcript: 't1', variables: {}, messages: [
    { id: 'created-user', role: 'user', text: 'U' }, { id: 'created-assistant', role: 'assistant', text: 'A' },
  ] }), async indices => events.push(['render', ...indices]), lodash);
  host.eventSource.on('message_sent', async () => { events.push(['sent']); await gate.promise; });
  host.eventSource.on('message_received', () => events.push(['received']));
  const creating = api.createChatMessages([{ role: 'user', message: 'U' }, { role: 'assistant', message: 'A' }]);
  await new Promise(resolve => setImmediate(resolve));
  api.replaceSnapshot({ epoch: 'e', transcript: 't2', messages: [{ id: 'replacement', role: 'assistant', text: 'Other' }] });
  gate.resolve(); await creating;
  assert.deepEqual(events, [['sent']]);
});

test('created message events follow a surviving message after an awaited listener shifts its index', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const host = runtime(); const gate = deferred(); const events = [];
  const snapshot = { epoch: 'e', transcript: 't0', messages: [], variables: {} };
  const vars = createTavernVariables({}, snapshot.messages, assert.fail, assert.fail, lodash);
  const assistant = { id: 'created-assistant', role: 'assistant', text: 'A' };
  const api = host.createMessages(snapshot, vars, async () => ({ transcript: 't1', variables: {}, messages: [
    { id: 'created-user', role: 'user', text: 'U' }, assistant,
  ] }), async indices => events.push(['render', ...indices]), lodash);
  host.eventSource.on('message_sent', async index => { events.push(['sent', index]); await gate.promise; });
  host.eventSource.on('message_received', index => events.push(['received', index]));
  const creating = api.createChatMessages([{ role: 'user', message: 'U' }, { role: 'assistant', message: 'A' }]);
  await new Promise(resolve => setImmediate(resolve));
  api.replaceSnapshot({ epoch: 'e', transcript: 't2', messages: [assistant] });
  gate.resolve(); await creating;
  assert.deepEqual(events, [['sent', 0], ['received', 0], ['render', 0]]);
});


test('trigger prepares variables before awaiting native terminal and distinguishes await from immediate return', async () => {
  const { createSlash, eventSource } = runtime();
  const order=[];const failures=[];let request;
  eventSource.on('generation_started',async(type,options,dryRun)=>{
    assert.equal(type,'normal');assert.equal(dryRun,false);assert.equal(options.force_chid,undefined);
    await Promise.resolve();order.push('started');
  });
  eventSource.on('GENERATION_AFTER_COMMANDS',()=>order.push('after_commands'));
  const prepare=async(input,ordered,stopped,dispatch)=>{
    assert.equal(input,'');assert.equal(ordered,undefined);assert.equal(stopped(),false);
    const receipt=await dispatch({transcript:'identity'});
    assert.equal(receipt.variables.chat.revision,'1');
    order.push('accepted');
  };
  const slash=createSlash(async(method,args)=>{
    request=args;order.push([method,args.epoch,args.history_plan.transcript]);
    return {variables:{chat:{revision:'1'}}};
  },async()=>order.push('flush'),'epoch',async id=>order.push(['refresh',id]),error=>failures.push(String(error)),prepare);
  assert.equal(await slash.api.triggerSlash('/trigger'),'');
  assert.deepEqual(order,[]);
  await new Promise(resolve=>setTimeout(resolve,5));
  assert.deepEqual(order,['flush','started','flush','after_commands','flush',['trigger','epoch','identity'],'accepted']);
  slash.onEvent({type:'trigger_result',trigger_id:request.trigger_id,assistant_message_id:'assistant'});
  await new Promise(resolve=>setTimeout(resolve,5));
  assert.deepEqual(order.slice(-2),[['refresh','assistant'],['refresh',undefined]]);
  assert.equal(slash.activeTriggers(),0);
  assert.deepEqual(failures,[]);
  let finished=false;
  const pending=slash.api.triggerSlash('/trigger await=true').then(value=>{finished=true;return value;});
  await new Promise(resolve=>setTimeout(resolve,5));assert.equal(finished,false);
  slash.onEvent({type:'trigger_result',trigger_id:'unrelated',assistant_message_id:'wrong'});
  assert.equal(finished,false);
  slash.onEvent({type:'trigger_result',trigger_id:request.trigger_id,assistant_message_id:'second'});
  assert.equal(await pending,'');
  assert.deepEqual(order.slice(-2),[['refresh','second'],['refresh',undefined]]);
  await assert.rejects(slash.api.triggerSlash('/trigger | /send duplicate'),/tavern_unsupported/);
  const failing=createSlash(async()=>{throw new Error('provider_failure');},async()=>{},'epoch',assert.fail,error=>failures.push(String(error)),prepare);
  await assert.rejects(failing.api.triggerSlashWithResult('/trigger await=true'),/provider_failure/);
  assert.equal(await failing.api.triggerSlash('/trigger'),'');
  await new Promise(resolve=>setTimeout(resolve,5));assert.deepEqual(failures,['Error: provider_failure']);
});


test('trigger keeps a terminal arriving before preparation acknowledgement and refreshes partial text before rejecting', async()=>{
  const {createSlash}=runtime();const order=[];
  const slash=createSlash(async(_method,args)=>{
    slash.onEvent({type:'trigger_result',trigger_id:args.trigger_id,assistant_message_id:'partial',code:'cancelled',message:'Cancelled'});
    await new Promise(resolve=>setTimeout(resolve,5));order.push('ack');return {variables:{}};
  },async()=>{},'epoch',async id=>order.push(['refresh',id]),assert.fail,
  async(_input,_order,_stopped,dispatch)=>{await dispatch({});order.push('variables');});
  await assert.rejects(slash.api.triggerSlash('/trigger await=true'),/cancelled/);
  // The command answers as soon as the receipt arrives, without waiting for the
  // preparation it overtook, and the render of the message that receipt names
  // is started by the command instead of waiting for that preparation. The
  // ordinary snapshot read is not this task's to make any more.
  assert.deepEqual(order,[['refresh','partial']]);
  await new Promise(resolve=>setTimeout(resolve,5));
  assert.deepEqual(order,[['refresh','partial'],'ack','variables']);
  assert.equal(slash.activeTriggers(),0);
});

test('a failed trigger without a message reports its terminal error without waiting for a refresh', async () => {
  const { createSlash } = runtime();
  const reads = []; let triggerId;
  const slash = createSlash(async (_method, args) => { triggerId = args.trigger_id; return {}; },
    async () => {}, 'epoch', async id => { reads.push(id); throw new Error('snapshot_failed'); }, assert.fail,
    async (_input, _order, _stopped, dispatch) => { await dispatch({}); });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.ok(triggerId);
  slash.onEvent({ type: 'trigger_result', trigger_id: triggerId, code: 'generation_cancelled', message: 'cancelled' });
  await assert.rejects(pending, /generation_cancelled: cancelled/);
  assert.deepEqual(reads, []);
  assert.equal(slash.activeTriggers(), 0);
});


test('native trigger waits beyond the ordinary bridge request timeout', async()=>{
  const source=readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js',import.meta.url),'utf8');
  const send=source.match(/function send\(method, args = \{\}\) \{[\s\S]*?\n\}/)[0];
  const requests=new Map();const timers=[];let id=0;const posts=[];
  const context={requests,disconnected:false,crypto:{randomUUID:()=>String(++id)},window:{postMessage:message=>posts.push(message)},
    setTimeout:(callback,delay)=>{timers.push({callback,delay});return timers.length;}};
  runInNewContext(send+';globalThis.send=send;',context);
  const trigger=context.send('trigger');const ordinary=context.send('bootstrap');
  assert.equal(timers.length,1);assert.equal(timers[0].delay,15000);
  const failed=assert.rejects(ordinary,/tavern_request_timeout/);timers[0].callback();await failed;
  assert.equal(requests.has('1'),true);requests.get('1').resolve({assistant_message_id:'persisted'});
  assert.equal((await trigger).assistant_message_id,'persisted');assert.equal(posts.length,2);
});

test('a bridge postMessage failure releases its request and timeout', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const send = source.match(/function send\(method, args = \{\}\) \{[\s\S]*?\n\}/)[0];
  const requests = new Map(); const timers = new Set(); let id = 0;
  const context = { requests, disconnected: false, crypto: { randomUUID: () => String(++id) },
    window: { postMessage: () => { throw new Error('clone_failed'); } },
    setTimeout: () => { const timer = {}; timers.add(timer); return timer; },
    clearTimeout: timer => timers.delete(timer) };
  runInNewContext(`${send};globalThis.sendRequest=send;`, context);
  await assert.rejects(context.sendRequest('trigger', { callback() {} }), /clone_failed/);
  assert.equal(requests.size, 0);
  await assert.rejects(context.sendRequest('bootstrap', { callback() {} }), /clone_failed/);
  assert.equal(requests.size, 0);
  assert.equal(timers.size, 0);
});

test('a disconnected host rejects later requests without sending them to the dead bridge', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const prefix = source.slice(0, source.indexOf('\ntry {\n  const bootstrap'));
  assert.ok(prefix.trimEnd().endsWith("window.addEventListener('error', event => fail(event.error ?? new Error(event.message)));"));
  const listeners = new Map(); const posts = []; const status = { textContent: '' };
  const window = {
    addEventListener: (type, listener) => listeners.set(type, listener),
    postMessage: message => posts.push(message),
  };
  const context = { window, document: { querySelector: () => status }, crypto, setTimeout, clearTimeout };
  runInNewContext(`${prefix}\nglobalThis.sendRequest = send; globalThis.pendingRequests = requests;\n})();`, context);
  const pending = context.sendRequest('trigger');
  listeners.get('message')({ source: window, data: { channel: 'kevera-disconnected' } });
  await assert.rejects(pending, /tavern_disconnected/);
  await assert.rejects(context.sendRequest('trigger'), /tavern_disconnected/);
  assert.equal(context.pendingRequests.size, 0);
  assert.equal(posts.length, 1);
  assert.equal(status.textContent, 'tavern_disconnected');
});


test('host settings debounce flushes before generation and preserves edits during acknowledgments', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const calls = []; const started = deferred(); const release = deferred();
  const queue = globalThis.createTavernVariables({}, [], assert.fail, assert.fail, {});
  const host = runtime().createStHost({ epoch: 'e', conversation_id: 'chat', locale: 'zh',
    host_settings: { revision: '', settings: {} } }, queue, async (method, args) => {
    calls.push({ method, ...structuredClone(args) });
    if (calls.length === 1) { started.resolve(); await release.promise; }
    return { revision: `r${calls.length}` };
  }, assert.fail);
  const settings = host.context.extensionSettings;
  settings.mvu_settings = { value: 1 }; host.context.saveSettingsDebounced();
  settings.mvu_settings.value = 2; host.context.saveSettingsDebounced();
  assert.equal(calls.length, 0);
  const flushed = queue.flush(); await started.promise;
  assert.equal(JSON.parse(calls[0].settings_json).mvu_settings.value, 2);
  settings.mvu_settings.value = 3; host.context.saveSettingsDebounced();
  release.resolve(); await flushed;
  assert.equal(calls.length, 2);
  assert.equal(calls[1].expected_revision, 'r1');
  assert.equal(JSON.parse(calls[1].settings_json).mvu_settings.value, 3);
  assert.equal(settings.mvu_settings.value, 3);
  assert.equal(host.context.getCurrentChatId(), 'chat');
  assert.equal(host.context.getCurrentLocale(), 'zh');
  assert.equal(await host.api.getTavernHelperVersion(), '4.9.5-kevera.1');
  host.replaceSnapshot({ revision: 'r3', settings: { mvu_settings: { value: 4 } } });
  assert.equal(host.context.extensionSettings, settings);
  assert.equal(settings.mvu_settings.value, 4);
});

test('host settings reads the JSON value actually persisted after a save', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = globalThis.createTavernVariables({}, [], assert.fail, assert.fail, {});
  let submitted;
  const host = runtime().createStHost({ epoch: 'e', host_settings: { revision: '', settings: {} } },
    queue, async (_method, args) => { submitted = JSON.parse(args.settings_json); return { revision: 'r1' }; }, assert.fail);
  const settings = host.context.extensionSettings;
  settings.mvu_settings = { limit: Infinity, optional: undefined, exotic: new Map([['key', 1]]) };
  const held = settings.mvu_settings;
  host.context.saveSettingsDebounced();
  await queue.flush();
  assert.deepEqual(submitted, { mvu_settings: { limit: null, exotic: {} } });
  assert.equal(settings.mvu_settings, held);
  assert.equal(held.limit, null);
  assert.equal(Object.hasOwn(held, 'optional'), false);
  assert.deepEqual(held.exotic, {});
  host.replaceSnapshot({ revision: 'r1', settings: submitted });
  assert.equal(held.limit, null);
});

test('failed host settings persistence rejects the shared barrier', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const errors = [];
  const queue = globalThis.createTavernVariables({}, [], assert.fail, error => errors.push(error), {});
  const failure = new Error('tavern_conflict');
  const host = runtime().createStHost({ epoch: 'e', host_settings: { revision: 'old', settings: {} } },
    queue, async () => { throw failure; }, assert.fail);
  host.context.extensionSettings.mvu_settings = { value: 1 };
  host.context.saveSettingsDebounced();
  await assert.rejects(queue.flush(), failure);
  assert.equal(errors[0], failure);
  assert.throws(host.context.saveSettingsDebounced, failure);
});

test('oversized host settings reject before poisoning the shared queue', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const calls = []; const errors = [];
  const queue = globalThis.createTavernVariables({}, [], assert.fail, error => errors.push(error), {});
  const host = runtime().createStHost({ epoch: 'e', host_settings: { revision: 'r0', settings: {} } },
    queue, async (_method, args) => {
      calls.push(args);
      if (Buffer.byteLength(args.settings_json) > 10 * 1024 * 1024) throw new Error('prompt_expansion_limit');
      return { revision: 'r1' };
    }, assert.fail);
  const settings = host.context.extensionSettings;
  settings.large = '界'.repeat(4 * 1024 * 1024);
  host.context.saveSettingsDebounced();
  await assert.rejects(queue.flush(), /prompt_expansion_limit/);
  assert.equal(calls.length, 0);
  settings.large = 'small';
  host.context.saveSettingsDebounced();
  await queue.flush();
  assert.equal(calls.length, 1);
  assert.deepEqual(errors, []);
});


test('a prompt callback cannot keep a trigger task registered or delay a refresh', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = [];
  const slash = createSlash(async (method, args) => { calls.push({ method, args }); return { variables: {} }; },
    async () => {}, 'epoch', async id => calls.push({ method: 'refresh', args: id }), assert.fail,
    async (_input, _order, _stopped, dispatch) => { await dispatch({ transcript: 'identity' }); });
  const pending = slash.api.triggerSlash('/trigger await=true');
  await new Promise(resolve => setTimeout(resolve, 5));
  const trigger = calls.find(call => call.method === 'trigger');
  assert.equal(slash.activeTriggers(), 1);
  slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
    data: { prompt: [{ role: 'system', content: 'A' }] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  // The prompt callback and the terminal receipt travel over this boundary too;
  // neither of them is a trigger task, so neither may extend the guard.
  assert.equal(calls.filter(call => call.method === 'completePrompt').length, 1);
  assert.equal(slash.activeTriggers(), 1);
  slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, assistant_message_id: 'assistant' });
  assert.equal(await pending, '');
  assert.equal(slash.activeTriggers(), 0);
  // A trigger that fails before Core accepts it leaves no task either.
  const failing = createSlash(async () => { throw new Error('provider_failure'); }, async () => {}, 'epoch',
    async () => {}, assert.fail, async (_input, _order, _stopped, dispatch) => { await dispatch({}); });
  await assert.rejects(failing.api.triggerSlashWithResult('/trigger await=true'), /provider_failure/);
  assert.equal(failing.activeTriggers(), 0);
});

test('the prompt callback waits for the trigger preparation and its activated listeners', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const order = []; const gate = deferred();
  const activated = async () => { await gate.promise; order.push('activated'); };
  eventSource.on('world_info_activated', activated);
  try {
    const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; }, async () => {}, 'epoch',
      async () => {}, assert.fail, async (_input, _order, _stopped, dispatch) => {
        await dispatch({ transcript: 'identity' });
        // An activation listener that writes variables before answering is the
        // normal case the callback must not overtake.
        await eventSource.emit('world_info_activated', [{ uid: 1 }]);
        order.push('prepared');
      });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
      data: { prompt: [{ role: 'system', content: 'A' }] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    // Core emits `prompt` on its own channel: the listener has not finished, so
    // the callback has nothing to answer with yet.
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
    assert.deepEqual(order, []);
    gate.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['activated', 'prepared']);
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 1);
    slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, assistant_message_id: 'assistant' });
    assert.equal(await pending, '');
  } finally {
    eventSource.removeListener('world_info_activated', activated);
  }
});

test('helper generate also answers the prompt callback only after its activation listeners', async () => {
  const { createGenerations, eventSource } = runtime();
  const calls = []; const order = []; const gate = deferred();
  eventSource.on('world_info_activated', async () => { await gate.promise; order.push('activated'); });
  const engine = createGenerations(async (method, args) => {
    calls.push({ method, args }); return { variables: { global: { revision: '1' }, chat: { revision: '1' } } };
  }, async () => {}, 'e', assert.fail, async input => input,
  async (_input, _order, _stopped, dispatch) => {
    await dispatch({});
    await eventSource.emit('world_info_activated', [{ uid: 2 }]);
    order.push('prepared');
  });
  const request = engine.api.generate({ generation_id: 'gated', user_input: 'x' });
  await new Promise(resolve => setTimeout(resolve, 5));
  engine.onEvent({ type: 'prompt', generation_id: 'gated', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] } });
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
  gate.resolve();
  await new Promise(resolve => setTimeout(resolve, 5));
  assert.deepEqual(order, ['activated', 'prepared']);
  assert.equal(calls.filter(call => call.method === 'completePrompt').length, 1);
  engine.onEvent({ type: 'completed', generation_id: 'gated', text: 'ok' });
  assert.equal(await request, 'ok');
});

test('a snapshot refresh cannot orphan a settings object a script still holds', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const queue = globalThis.createTavernVariables({}, [], assert.fail, assert.fail, {});
  let revision = 0;
  const host = runtime().createStHost({ epoch: 'e', conversation_id: 'chat', locale: 'zh',
    host_settings: { revision: 'r0', settings: { MyScript: { enabled: false, nested: { level: 0 } } } } },
    queue, async () => ({ revision: `r${++revision}` }), assert.fail);
  const settings = host.context.extensionSettings;
  const config = settings.MyScript;
  const nested = settings.MyScript.nested;
  host.replaceSnapshot({ revision: 'r0', settings: { MyScript: { enabled: false, nested: { level: 0 } } } });
  assert.equal(settings.MyScript, config);
  assert.equal(settings.MyScript.nested, nested);
  config.enabled = true;
  nested.level = 7;
  host.context.saveSettingsDebounced();
  await queue.flush();
  assert.equal(config.enabled, true);
  // A real external change is adopted into the same objects rather than
  // replacing them under the running script.
  host.replaceSnapshot({ revision: 'r9', settings: { MyScript: { enabled: false, nested: { level: 9 } } } });
  assert.equal(settings.MyScript, config);
  assert.equal(settings.MyScript.nested, nested);
  assert.equal(config.nested.level, 9);
  assert.deepEqual(Object.keys(settings), ['MyScript']);
  host.replaceSnapshot({ revision: 'r10', settings: { Other: {} } });
  assert.deepEqual(Object.keys(settings), ['Other']);
});

test('an external settings update keeps the identity of unchanged array elements', async () => {
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const calls = [];
  const queue = globalThis.createTavernVariables({}, [], assert.fail, assert.fail, {});
  const host = runtime().createStHost({ epoch: 'e', host_settings: { revision: 'r1',
    settings: { MyScript: { rules: [{ id: 'r', enabled: false }], theme: 'old' } } } }, queue,
    async (method, args) => { calls.push({ method, ...structuredClone(args) }); return { revision: `r${calls.length + 1}` }; },
    assert.fail);
  const config = host.context.extensionSettings.MyScript;
  const rules = config.rules; const rule = rules[0];
  // The update changes only `theme`, so nothing may be rebuilt under the script:
  // `rules[0]` is held the same way `config` is.
  host.replaceSnapshot({ revision: 'r2', settings: { MyScript: { rules: [{ id: 'r', enabled: false }], theme: 'new' } } });
  assert.equal(host.context.extensionSettings.MyScript, config);
  assert.equal(config.rules, rules);
  assert.equal(config.rules[0], rule);
  assert.equal(config.theme, 'new');
  rule.enabled = true;
  host.context.saveSettingsDebounced();
  await queue.flush();
  assert.equal(calls[0].method, 'replaceHostSettings');
  assert.equal(JSON.parse(calls[0].settings_json).MyScript.rules[0].enabled, true);
  // A store that puts a different element in that position adopts it there too:
  // identity follows the position, as it follows the key for objects, so a stale
  // writer stays visible in the store instead of writing into an orphan that no
  // save would read.
  host.replaceSnapshot({ revision: 'r3', settings: { MyScript: { rules: [{ id: 'other', enabled: true }], theme: 'new' } } });
  assert.equal(config.rules, rules);
  assert.equal(config.rules.length, 1);
  assert.equal(config.rules[0], rule);
  assert.equal(config.rules[0].id, 'other');
  assert.equal(config.rules[0].enabled, true);
  // An element the store removed is gone from the published array.
  host.replaceSnapshot({ revision: 'r4', settings: { MyScript: { rules: [], theme: 'new' } } });
  assert.equal(config.rules, rules);
  assert.equal(config.rules.length, 0);
});

test('a settings snapshot keeps JSON keys named __proto__ as data', async () => {
  const queue = { flush: async () => {}, ensureReady() {}, enqueue: assert.fail };
  const host = runtime().createStHost({ epoch: 'e', host_settings: {
    revision: 'r0', settings: { mvu_settings: {} },
  } }, queue, assert.fail, assert.fail);
  const incoming = JSON.parse('{"mvu_settings":{"__proto__":{"value":7}}}');
  host.replaceSnapshot({ revision: 'r1', settings: incoming });
  const settings = host.context.extensionSettings.mvu_settings;
  assert.equal(Object.hasOwn(settings, '__proto__'), true);
  assert.equal(Object.getPrototypeOf(settings), Object.prototype);
  assert.equal(JSON.stringify(settings), '{"__proto__":{"value":7}}');
});

test('setChatMessages initializes all existing swipes and preserves later variable edits', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const snapshot = {epoch:'e',transcript:'t',messages:[{id:'new',text:'NEW',name:'C',role:'assistant',
    swipe_id:1,swipe_ids:['old','new'],swipes:['OLD','NEW'],is_hidden:false}],variables:{}};
  for (const id of ['old','new']) snapshot.variables[`message:${id}`] = {
    version:{owner:`message:${id}`,scope:{type:'message',message_id:id},revision:'r0',epoch:'e'},variables_json:'{}',
  };
  const entered = deferred(), release = deferred(); const calls = []; let refreshed = 0;
  const send = async (method,args) => {
    calls.push({method,args:structuredClone(args)});
    if (method === 'replaceVariables') return {version:{...args.expected,revision:'r2'}};
    entered.resolve(); await release.promise;
    return {transcript:'t',updated_variables:Object.fromEntries(args.changes[0].swipe_variables.map(write => [
      write.expected.scope.message_id,{version:{...write.expected,revision:'r1'}}]))};
  };
  const vars = globalThis.createTavernVariables(snapshot.variables,snapshot.messages,send,assert.fail,lodash);
  const messages = runtime().createMessages(snapshot,vars,send,async () => refreshed++,lodash);
  await assert.rejects(messages.setChatMessages([{message_id:0,swipes_data:[{}]}]),/swipe count change/);
  await assert.rejects(messages.setChatMessages([{message_id:0,swipes_data:[{},'invalid']}]),/must_be_object/);
  assert.equal(calls.length,0);
  const saving = messages.setChatMessages([{message_id:0,swipes_data:[{stat_data:{hp:1}},{stat_data:{hp:2}}]}]);
  assert.equal(vars.api.getVariables({type:'message',message_id:0}).stat_data.hp,2);
  await entered.promise;
  vars.api.replaceVariables({stat_data:{hp:3}},{type:'message',message_id:0});
  release.resolve(); await saving; await vars.flush();
  assert.equal(refreshed,1);
  assert.equal(calls[0].method,'setMessages');
  assert.equal(calls[0].args.changes[0].swipe_variables.length,2);
  assert.equal(calls[1].args.expected.revision,'r1');
  const result = messages.getChatMessages(0,{include_swipes:true})[0];
  assert.equal(result.swipes_data[0].stat_data.hp,1);
  assert.equal(result.swipes_data[1].stat_data.hp,3);
  assert.equal(result.swipes.join(','),'OLD,NEW');
});

test('setChatMessages rejects a null swipe variable without clearing stored data', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const message = { id: 'new', text: 'NEW', name: 'C', role: 'assistant', swipe_id: 1,
    swipe_ids: ['old', 'new'], swipes: ['OLD', 'NEW'], is_hidden: false };
  const variables = Object.fromEntries(['old', 'new'].map(id => [`message:${id}`, {
    version: { owner: `message:${id}`, scope: { type: 'message', message_id: id }, revision: 'r0', epoch: 'e' },
    variables_json: JSON.stringify({ hp: id === 'new' ? 9 : 1 }),
  }]));
  const snapshot = { epoch: 'e', transcript: 't', messages: [message], variables };
  const calls = [];
  const send = async (_method, args) => {
    calls.push(args);
    return { transcript: 't', updated_variables: Object.fromEntries(args.changes[0].swipe_variables.map(write => [
      write.expected.scope.message_id, { version: write.expected },
    ])) };
  };
  const vars = createTavernVariables(variables, snapshot.messages, send, assert.fail, lodash);
  const messages = runtime().createMessages(snapshot, vars, send, async () => {}, lodash);
  await assert.rejects(messages.setChatMessages([{ message_id: 0, swipes_data: [{ hp: 1 }, null] }]), /must_be_object/);
  assert.equal(vars.api.getVariables({ type: 'message', message_id: 0 }).hp, 9);
  assert.equal(calls.length, 0);
});

test('ST chat shares mutable variables with helper APIs and saves every swipe through one barrier', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const runtimeApi = runtime(); const calls = []; const entered = deferred(); const release = deferred();
  const version = id => ({ owner: `message:${id}`, scope: { type: 'message', message_id: id }, revision: 'r0', epoch: 'e' });
  const snapshot = { epoch: 'e', transcript: 't', messages: [{ id: 'new', text: 'NEW', name: 'C', role: 'assistant',
    swipe_id: 1, swipe_ids: ['old', 'new'], swipes: ['OLD', 'NEW'], is_hidden: false }], variables: {
    'message:old': { version: version('old'), variables_json: '{"stat_data":{"hp":1}}' },
    'message:new': { version: version('new'), variables_json: '{"stat_data":{"hp":2}}' },
  } };
  const send = async (method, args) => {
    calls.push({ method, args: structuredClone(args) });
    if (method === 'replaceVariables') return { version: { ...args.expected, revision: 'helper-write' } };
    if (calls.length === 1) { entered.resolve(); await release.promise; }
    return Object.fromEntries(args.changes.map(change => [change.write.expected.scope.message_id,
      { version: { ...change.write.expected, revision: `r${calls.length}` } }]));
  };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, send, assert.fail, lodash);
  const messages = runtimeApi.createMessages(snapshot, vars, send, async () => {}, lodash);
  const context = runtimeApi.createStChat(snapshot, vars, messages, send, lodash);
  const heldChat = context.chat;
  const row = heldChat[0];
  assert.deepEqual(Object.keys(heldChat), ['0']);
  assert.equal(Array.from(heldChat)[0], row);
  row.variables[0].snapshot = true;
  row.variables[1].stat_data.hp = 3;
  assert.equal(vars.api.getVariables({ type: 'message', message_id: 0 }).stat_data.hp, 3);
  assert.equal(messages.getChatMessages(0, { include_swipes: true })[0].swipes_data[0].snapshot, true);
  assert.equal(context.hasPendingWrites(), true);
  const saving = context.saveChat(); await entered.promise;
  row.variables[1].stat_data.hp = 4;
  release.resolve(); await saving;
  assert.equal(calls.length, 2);
  assert.equal(calls[0].method, 'saveChat');
  assert.equal(calls[0].args.changes.length, 2);
  assert.equal(calls[0].args.changes[0].active_id, 'new');
  assert.equal(calls[1].args.changes[0].write.expected.revision, 'r1');
  assert.equal(JSON.parse(calls[1].args.changes[0].write.variables_json).stat_data.hp, 4);
  row.variables = row.variables.map(value => lodash.omit(value, 'stat_data'));
  assert.equal(vars.api.getVariables({ type: 'message', message_id: 0 }).stat_data, undefined);
  await vars.flush(); // Flush catches the script's own not-yet-fired debounce.
  assert.equal(calls.length, 3);
  assert.equal(context.hasPendingWrites(), false);
  vars.api.replaceVariables({ stat_data: { hp: 9 } }, { type: 'message', message_id: 0 });
  assert.equal(row.variables[1].stat_data.hp, 9);
  await vars.flush();
  assert.equal(calls.length, 4);
  const before = JSON.stringify(row.variables);
  assert.throws(() => { row.variables = [{ changed: true }, { invalid: 1n }]; }, /BigInt/);
  assert.equal(JSON.stringify(row.variables), before);
  assert.equal(context.hasPendingWrites(), false);
  assert.throws(() => { row.variables = new Array(2); }, /tavern_unsupported/);
  assert.equal(JSON.stringify(row.variables), before);
  assert.throws(() => { row.mes = 'discarded edit'; }, /tavern_unsupported/);
  assert.throws(() => { row.variables.length = 10; }, /tavern_unsupported/);
  assert.throws(() => context.chat.push(row), /tavern_unsupported/);
  assert.equal(row.mes, 'NEW');
  const oldSwipe = JSON.stringify(vars.mutableMessageVariables('old'));
  vars.replaceSnapshots({ 'message:old': { version: version('old'), variables_json: oldSwipe } });
  assert.throws(() => { row.variables = [{ changed: true }, {}]; }, /swipe variables disappeared/);
  assert.equal(JSON.stringify(vars.mutableMessageVariables('old')), oldSwipe);
  snapshot.messages.splice(0, 1);
  assert.equal(context.chat, heldChat);
  assert.equal(heldChat.length, 0);
  assert.equal(heldChat.slice().length, 0);
  assert.throws(() => row.variables, /tavern_conflict/);
});

test('oversized saveChat batches reject before poisoning the shared queue', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = id => ({ owner: `message:${id}`, scope: { type: 'message', message_id: id }, revision: 'r0', epoch: 'e' });
  const snapshot = { epoch: 'e', messages: [{ id: 'm', text: 'reply', name: 'C', role: 'assistant',
    swipe_id: 1, swipe_ids: ['old', 'new'], swipes: ['old', 'reply'] }] };
  const slots = Object.fromEntries(['old', 'new'].map(id => [`message:${id}`, { version: version(id), variables_json: '{}' }]));
  const calls = []; const errors = [];
  const send = async (_method, args) => {
    calls.push(args);
    if (Buffer.byteLength(JSON.stringify(args.changes)) > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    return Object.fromEntries(args.changes.map(change => [change.write.expected.scope.message_id,
      { version: { ...change.write.expected, revision: 'r1' } }]));
  };
  const variables = createTavernVariables(slots, snapshot.messages, send, error => errors.push(error), lodash);
  const chat = runtime().createStChat(snapshot, variables, { transcript: () => 't' }, send, lodash);
  const row = chat.chat[0];
  const half = '界'.repeat(2 * 1024 * 1024);
  row.variables[0].text = half;
  row.variables[1].text = half;
  await assert.rejects(chat.saveChat(), /prompt_expansion_limit/);
  assert.equal(calls.length, 0);
  assert.equal(chat.hasPendingWrites(), true);
  row.variables[0].text = 'small';
  row.variables[1].text = 'small';
  await chat.saveChat();
  assert.equal(calls.length, 1);
  assert.deepEqual(errors, []);
});

test('saveChat size preflight reserves room for a pending swipe revision', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: '', epoch: 'e' };
  const snapshot = { epoch: 'e', messages: [{ id: 'm', text: 'reply', role: 'assistant',
    swipe_id: 0, swipe_ids: ['m'], swipes: ['reply'] }] };
  const calls = []; const errors = [];
  const started = deferred(); const release = deferred();
  const send = async (_method, args) => {
    calls.push(structuredClone(args.changes));
    if (calls.length === 1) { started.resolve(); await release.promise; }
    if (Buffer.byteLength(JSON.stringify(args.changes)) > 10 * 1024 * 1024) throw new Error('prompt_expansion_limit');
    return { m: { version: { ...args.changes[0].write.expected,
      revision: '00000000-0000-0000-0000-000000000001' } } };
  };
  const variables = createTavernVariables({ 'message:m': { version, variables_json: '{}' } }, snapshot.messages,
    send, error => errors.push(error), lodash);
  const chat = runtime().createStChat(snapshot, variables, { transcript: () => 't' }, send, lodash);
  const row = chat.chat[0];
  row.variables = [{ hp: 1 }];
  const first = chat.saveChat();
  await started.promise;
  const baseline = structuredClone(calls[0]);
  baseline[0].write.variables_json = '{"hp":1,"blob":""}';
  const remaining = 10 * 1024 * 1024 - Buffer.byteLength(JSON.stringify(baseline)) - 10;
  row.variables[0].blob = 'x'.repeat(remaining);
  const second = chat.saveChat();
  const rejected = assert.rejects(second, /prompt_expansion_limit/);
  row.variables[0].blob = 'small';
  release.resolve();
  await first;
  await rejected;
  assert.equal(calls.every(changes => Buffer.byteLength(JSON.stringify(changes)) <= 10 * 1024 * 1024), true);
  assert.deepEqual(errors, []);
  await chat.saveChat();
});

test('unchanged snapshot refresh keeps a held ST chat variable object writable', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: 'r0', epoch: 'e' };
  const snapshot = { epoch: 'e', messages: [{ id: 'm', swipe_ids: ['m'] }], variables: {
    'message:m': { version, variables_json: '{"count":1}' },
  } };
  const calls = [];
  const send = async (method, args) => {
    calls.push({ method, args: structuredClone(args) });
    return { m: { version: { ...version, revision: 'r1' } } };
  };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, send, assert.fail, lodash);
  const chat = runtime().createStChat(snapshot, vars, { transcript: () => 't' }, send, lodash);
  const held = chat.chat[0].variables[0];
  vars.replaceSnapshots({ 'message:m': { version: { ...version, revision: 'external' }, variables_json: '{"count":1}' } });
  assert.equal(chat.chat[0].variables[0], held);
  held.count = 2;
  await chat.saveChat();
  assert.equal(calls.length, 1);
  assert.equal(calls[0].args.changes[0].write.expected.revision, 'external');
  assert.equal(JSON.parse(calls[0].args.changes[0].write.variables_json).count, 2);
  vars.replaceSnapshots({ 'message:m': { version: { ...version, revision: 'r2' }, variables_json: '{"count":8}' } });
  assert.equal(chat.chat[0].variables[0].count, 8);
});

test('changed snapshot refresh keeps held ST chat variable references connected to saveChat', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: 'r0', epoch: 'e' };
  const snapshot = { epoch: 'e', messages: [{ id: 'm', swipe_ids: ['m'] }], variables: {
    'message:m': { version, variables_json: '{"count":1,"nested":{"level":1}}' },
  } };
  const calls = [];
  const send = async (_method, args) => {
    calls.push(structuredClone(args));
    return { m: { version: { ...version, revision: 'saved' } } };
  };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, send, assert.fail, lodash);
  const chat = runtime().createStChat(snapshot, vars, { transcript: () => 't' }, send, lodash);
  const held = chat.chat[0].variables[0];
  const nested = held.nested;
  vars.replaceSnapshots({ 'message:m': { version: { ...version, revision: 'external' },
    variables_json: '{"count":8,"nested":{"level":8}}' } });
  assert.equal(chat.chat[0].variables[0], held);
  assert.equal(held.nested, nested);
  assert.equal(nested.level, 8);
  nested.level = 9;
  await chat.saveChat();
  assert.equal(calls.length, 1);
  assert.equal(calls[0].changes[0].write.expected.revision, 'external');
  assert.equal(JSON.parse(calls[0].changes[0].write.variables_json).nested.level, 9);
});

test('saveChat keeps held swipe variable references connected to later saves', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'message:m', scope: { type: 'message', message_id: 'm' }, revision: 'r0', epoch: 'e' };
  const snapshot = { epoch: 'e', messages: [{ id: 'm', swipe_ids: ['m'] }], variables: {
    'message:m': { version, variables_json: '{"nested":{"level":1}}' },
  } };
  const calls = [];
  const send = async (method, args) => {
    calls.push({ method, args: structuredClone(args) });
    const saved = { version: { ...version, revision: `r${calls.length}` } };
    return method === 'replaceVariables' ? saved : { m: saved };
  };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, send, assert.fail, lodash);
  const chat = runtime().createStChat(snapshot, vars, { transcript: () => 't' }, send, lodash);
  const held = chat.chat[0].variables[0];
  const nested = held.nested;
  nested.level = 2;
  await chat.saveChat();
  assert.equal(chat.chat[0].variables[0], held);
  assert.equal(held.nested, nested);
  nested.level = 3;
  await chat.saveChat();
  assert.equal(calls.length, 2);
  assert.equal(JSON.parse(calls[1].args.changes[0].write.variables_json).nested.level, 3);
  vars.api.replaceVariables({ nested: { level: 4 } }, { type: 'message', message_id: 0 });
  await vars.flush();
  assert.equal(chat.chat[0].variables[0], held);
  assert.equal(held.nested, nested);
  assert.equal(nested.level, 4);
  nested.level = 5;
  await chat.saveChat();
  assert.equal(calls.length, 4);
  assert.equal(JSON.parse(calls[3].args.changes[0].write.variables_json).nested.level, 5);
});

test('a held ST chat swipe variable array keeps the swipe identities it exposed', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = id => ({ owner: `message:${id}`, scope: { type: 'message', message_id: id }, revision: 'r0', epoch: 'e' });
  const snapshot = { epoch: 'e', messages: [{ id: 'second', swipe_ids: ['first', 'second'] }], variables: {
    'message:first': { version: version('first'), variables_json: '{"value":"first"}' },
    'message:second': { version: version('second'), variables_json: '{"value":"second"}' },
  } };
  const vars = globalThis.createTavernVariables(snapshot.variables, snapshot.messages, assert.fail, assert.fail, lodash);
  const chat = runtime().createStChat(snapshot, vars, { transcript: () => 't' }, assert.fail, lodash);
  const held = chat.chat[0].variables;
  snapshot.messages[0].swipe_ids.reverse();
  held[0].value = 'held first';
  held[1] = { value: 'held second' };
  assert.equal(vars.mutableMessageVariables('first').value, 'held first');
  assert.equal(vars.mutableMessageVariables('second').value, 'held second');
  assert.equal(chat.chat[0].variables[0].value, 'held second');
});

test('the read-only ST chat view cannot change the canonical array structure', () => {
  const snapshot = { epoch: 'e', messages: [] };
  const view = runtime().createStChat(snapshot, { ensureReady() {} }, { transcript: () => 't' }, assert.fail, {}).chat;
  assert.throws(() => Object.preventExtensions(view), /tavern_unsupported/);
  assert.throws(() => Object.setPrototypeOf(view, null), /tavern_unsupported/);
  snapshot.messages.push({ id: 'next', text: 'reply' });
  assert.equal(view.length, 1);
  assert.equal(view[0].mes, 'reply');
});


test('a trigger cancelled while its activation listener hangs releases the guard and settles the command', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const order = []; const failures = []; const hung = deferred();
  const activated = async () => { await hung.promise; order.push('activated'); };
  let listeners = 0;
  const hook = () => { listeners++; };
  eventSource.on('world_info_activated', activated);
  eventSource.on('generate_after_data', hook);
  try {
    const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; },
      async () => {}, 'epoch', async id => calls.push({ method: 'refresh', args: id }), error => failures.push(String(error)),
      async (_input, _order, _stopped, dispatch) => {
        await dispatch({ transcript: 'identity' });
        // A listener that writes variables before answering is the normal case,
        // and it can also be the one that never answers.
        await eventSource.emit('world_info_activated', [{ uid: 1 }]);
        order.push('prepared');
      });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
      data: { prompt: [{ role: 'system', content: 'A' }] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
    assert.equal(slash.activeTriggers(), 1);
    // The generation is cancelled while that listener is still suspended. The
    // task must stop owning the host's refresh guard right away: otherwise no
    // ordinary refresh happens again for the rest of the session.
    slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, code: 'generation_cancelled', message: 'cancelled' });
    assert.equal(slash.activeTriggers(), 0);
    // The command settles here, without the listener ever being released: a
    // caller that clears its busy state in `finally` is not left waiting for
    // user code that may never return.
    let released = false;
    const caller = (async () => { try { await pending; } finally { released = true; } })();
    await assert.rejects(caller, /generation_cancelled/);
    assert.equal(released, true);
    // Nothing of the dead task is dispatched: no render, no snapshot read, and
    // no answer for a generation Core has already closed. The callback parked on
    // the gate was woken by the terminal, not by its preparation.
    assert.deepEqual(order, []);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
    assert.equal(listeners, 0);
    assert.deepEqual(failures, []);
    // The listener does return eventually. What is left of the preparation is a
    // continuation with nothing to dispatch.
    hung.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['activated', 'prepared']);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
    assert.equal(listeners, 0);
    assert.deepEqual(failures, []);
  } finally {
    eventSource.removeListener('world_info_activated', activated);
    eventSource.removeListener('generate_after_data', hook);
  }
});

test('a disconnected host releases a trigger that is still waiting on an activation listener', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const order = []; const hung = deferred();
  const activated = async () => { await hung.promise; order.push('activated'); };
  let listeners = 0;
  const hook = () => { listeners++; };
  eventSource.on('world_info_activated', activated);
  eventSource.on('generate_after_data', hook);
  try {
    const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; },
      async () => {}, 'epoch', async id => calls.push({ method: 'refresh', args: id }), assert.fail,
      async (_input, _order, _stopped, dispatch) => {
        await dispatch({ transcript: 'identity' });
        await eventSource.emit('world_info_activated', [{ uid: 1 }]);
        order.push('prepared');
      });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
      data: { prompt: [{ role: 'system', content: 'A' }] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    slash.disconnect(new Error('bridge lost'));
    assert.equal(slash.activeTriggers(), 0);
    let released = false;
    const caller = (async () => { try { await pending; } finally { released = true; } })();
    await assert.rejects(caller, /tavern_disconnected/);
    assert.equal(released, true);
    // A disconnected host is not asked to render the message or to read a
    // snapshot, and the late preparation of the dead task dispatches nothing.
    assert.deepEqual(order, []);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
    assert.equal(listeners, 0);
    hung.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['activated', 'prepared']);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
    assert.equal(listeners, 0);
  } finally {
    eventSource.removeListener('world_info_activated', activated);
    eventSource.removeListener('generate_after_data', hook);
  }
});

test('a disconnect releases a trigger waiting in a prelude listener', async () => {
  const { createSlash, eventSource } = runtime();
  const entered = deferred(); const release = deferred(); const calls = [];
  const listener = async () => { entered.resolve(); await release.promise; };
  const later = () => calls.push('later prelude');
  eventSource.on('generation_started', listener);
  eventSource.on('GENERATION_AFTER_COMMANDS', later);
  try {
    const slash = createSlash(async method => { calls.push(method); throw new Error('tavern_disconnected'); },
      async () => {}, 'epoch', async () => {}, assert.fail,
      async (_input, _order, _stopped, dispatch) => { await dispatch({ transcript: 'identity' }); });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await entered.promise;
    slash.disconnect(new Error('bridge lost'));
    const outcome = await Promise.race([
      pending.then(() => 'resolved', error => error.message),
      new Promise(resolve => setTimeout(() => resolve('still waiting'), 30)),
    ]);
    assert.match(outcome, /tavern_disconnected/);
    assert.equal(slash.activeTriggers(), 0);
    release.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(calls, []);
  } finally {
    release.resolve();
    eventSource.removeListener('generation_started', listener);
    eventSource.removeListener('GENERATION_AFTER_COMMANDS', later);
  }
});

test('a trigger that ends inside the first prompt stage never enters the second', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const flushes = []; const order = []; const hung = deferred();
  const stage = async () => {
    order.push('generate_after_data:entered');
    await hung.promise;
    order.push('generate_after_data:returned');
  };
  const settings = () => order.push('chat_completion_settings_ready');
  eventSource.on('generate_after_data', stage);
  eventSource.on('chat_completion_settings_ready', settings);
  try {
    const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; },
      async () => { flushes.push(calls.length); }, 'epoch', async () => {}, assert.fail,
      async (_input, _order, _stopped, dispatch) => { await dispatch({ transcript: 'identity' }); });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    const preludeBarriers = flushes.length;
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
      data: { prompt: [{ role: 'system', content: 'A' }] }, settings: { model: 'ke-model', stream: true, tools: [] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['generate_after_data:entered']);
    // The generation is cancelled while a listener of that stage is suspended.
    // The stage boundary is where user listeners of the next stage would run and
    // where their variable writes would be committed, so the callback has to
    // notice the end before it crosses it.
    slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, code: 'generation_cancelled', message: 'cancelled' });
    await assert.rejects(pending, /generation_cancelled/);
    hung.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['generate_after_data:entered', 'generate_after_data:returned']);
    assert.equal(flushes.length, preludeBarriers);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
  } finally {
    eventSource.removeListener('generate_after_data', stage);
    eventSource.removeListener('chat_completion_settings_ready', settings);
  }
});

test('a trigger that ends inside the settings stage is never answered or flushed', async () => {
  const { createSlash, eventSource } = runtime();
  const calls = []; const flushes = []; const order = []; const hung = deferred();
  const stage = async () => {
    order.push('chat_completion_settings_ready:entered');
    await hung.promise;
    order.push('chat_completion_settings_ready:returned');
  };
  eventSource.on('chat_completion_settings_ready', stage);
  try {
    const slash = createSlash(async (method, args) => { calls.push({ method, args }); return {}; },
      async () => { flushes.push(calls.length); }, 'epoch', async () => {}, assert.fail,
      async (_input, _order, _stopped, dispatch) => { await dispatch({ transcript: 'identity' }); });
    const pending = slash.api.triggerSlash('/trigger await=true');
    await new Promise(resolve => setTimeout(resolve, 5));
    const trigger = calls.find(call => call.method === 'trigger');
    const preludeBarriers = flushes.length;
    slash.onEvent({ type: 'prompt', trigger_id: trigger.args.trigger_id, generation_id: 'native', request_id: 'rq',
      data: { prompt: [{ role: 'system', content: 'A' }] }, settings: { model: 'ke-model', stream: true, tools: [] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.deepEqual(order, ['chat_completion_settings_ready:entered']);
    slash.onEvent({ type: 'trigger_result', trigger_id: trigger.args.trigger_id, code: 'generation_cancelled', message: 'cancelled' });
    await assert.rejects(pending, /generation_cancelled/);
    hung.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    // Core is never answered for a generation that is over, and the flush that
    // would commit this stage's writes does not run either.
    assert.deepEqual(order, ['chat_completion_settings_ready:entered', 'chat_completion_settings_ready:returned']);
    assert.equal(flushes.length, preludeBarriers);
    assert.deepEqual(calls.map(call => call.method), ['trigger']);
  } finally {
    eventSource.removeListener('chat_completion_settings_ready', stage);
  }
});

test('a generation that fails while its preparation hangs leaves no gate for a reused id', async () => {
  const { createGenerations, eventSource } = runtime();
  const calls = []; const first = deferred(); const second = deferred();
  const activated = async () => {
    const wait = calls.filter(call => call.method === 'generate').length === 1 ? first : second;
    await wait.promise;
  };
  eventSource.on('world_info_activated', activated);
  try {
    const engine = createGenerations(async (method, args) => {
      calls.push({ method, args }); return { variables: { global: { revision: '1' } } };
    }, async () => {}, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => {
      await dispatch({ transcript: 'identity' });
      await eventSource.emit('world_info_activated', [{ uid: 1 }]);
    });
    const failed = engine.api.generate({ generation_id: 'reused', user_input: 'x' });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(engine.api.stopGenerationById('reused'), true);
    engine.onEvent({ type: 'failed', generation_id: 'reused', code: 'cancelled', message: 'cancelled' });
    await assert.rejects(failed, /cancelled/);
    // The id is free again, so the gate it used must be too: the next
    // generation waits on its own preparation, not on the suspended one.
    const live = engine.api.generate({ generation_id: 'reused', user_input: 'y' });
    await new Promise(resolve => setTimeout(resolve, 5));
    const runs = calls.filter(call => call.method === 'generate').map(call => call.args.run_id);
    assert.equal(runs.length, 2);
    assert.ok(runs[0] && runs[1] && runs[0] !== runs[1]);
    engine.onEvent({ type: 'prompt', generation_id: 'reused', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
    // Releasing the dead generation's listener must not release this one.
    first.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
    assert.equal(calls.filter(call => call.method === 'stopGeneration').length, 0);
    second.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 1);
    engine.onEvent({ type: 'completed', generation_id: 'reused', text: 'ok' });
    assert.equal(await live, 'ok');
  } finally {
    eventSource.removeListener('world_info_activated', activated);
  }
});

test('a generation that ends while its activation listener hangs drops its parked prompt callback', async () => {
  const { createGenerations, eventSource } = runtime();
  const calls = []; const hung = deferred();
  const activated = async () => { await hung.promise; };
  let listeners = 0;
  const hook = () => { listeners++; };
  eventSource.on('world_info_activated', activated);
  eventSource.on('generate_after_data', hook);
  try {
    const engine = createGenerations(async (method, args) => {
      calls.push({ method, args }); return { variables: { global: { revision: '1' } } };
    }, async () => {}, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => {
      await dispatch({ transcript: 'identity' });
      await eventSource.emit('world_info_activated', [{ uid: 1 }]);
    });
    const request = engine.api.generate({ generation_id: 'gated', user_input: 'x' });
    await new Promise(resolve => setTimeout(resolve, 5));
    engine.onEvent({ type: 'prompt', generation_id: 'gated', request_id: 'rq', data: { prompt: [{ role: 'user', content: 'U' }] } });
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
    // The generation is over before its preparation ever answered.
    engine.onEvent({ type: 'completed', generation_id: 'gated', text: 'ok' });
    assert.equal(await request, 'ok');
    hung.resolve();
    await new Promise(resolve => setTimeout(resolve, 5));
    // A callback woken by the terminal of its own generation has nothing to
    // expand and no reply to send.
    assert.equal(listeners, 0);
    assert.equal(calls.filter(call => call.method === 'completePrompt').length, 0);
  } finally {
    eventSource.removeListener('world_info_activated', activated);
    eventSource.removeListener('generate_after_data', hook);
  }
});

test('a disconnected generation does not resume preparation or start a new one', async () => {
  const { createGenerations, eventSource } = runtime();
  const prepared = deferred(); const calls = [];
  const listener = () => calls.push('generation stage');
  eventSource.on('GENERATION_AFTER_COMMANDS', listener);
  try {
    const engine = createGenerations(async method => { calls.push(method); return {}; },
      async () => { calls.push('flush'); }, 'epoch', assert.fail,
      async () => { calls.push('prepare input'); return prepared.promise; },
      async (_input, _order, _stopped, dispatch) => { await dispatch(); });
    const pending = engine.api.generate({ generation_id: 'before-disconnect' });
    assert.deepEqual(calls, ['prepare input']);
    engine.disconnect(new Error('tavern_disconnected'));
    await assert.rejects(pending, /tavern_disconnected/);
    const after = engine.api.generate({ generation_id: 'after-disconnect' });
    const outcome = await Promise.race([
      after.then(() => 'resolved', error => error.message),
      new Promise(resolve => setTimeout(() => resolve('still waiting'), 30)),
    ]);
    prepared.resolve('text');
    await new Promise(resolve => setTimeout(resolve, 5));
    assert.match(outcome, /tavern_disconnected/);
    assert.deepEqual(calls, ['prepare input']);
  } finally {
    prepared.resolve('text');
    eventSource.removeListener('GENERATION_AFTER_COMMANDS', listener);
  }
});

test('world book drafts protect only the entries a user actually edited', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const drafts = globalThis.createWorldbookDrafts();
  const stored = (uid, name) => ({ uid, name, content: `${name} content`, enabled: false });
  // Displaying an entry must not create a draft, or an external update stays
  // invisible behind the first-rendered values while the save button writes
  // them back.
  assert.deepEqual(drafts.view('book', stored('a', 'first')), { name: 'first', content: 'first content', enabled: false });
  assert.deepEqual(drafts.view('book', stored('a', 'updated')), { name: 'updated', content: 'updated content', enabled: false });
  // An edit is what a rebuild has to keep alive.
  const first = drafts.edit('book', 'a', { name: 'mine', content: 'edited', enabled: true }, stored('a', 'updated'));
  assert.deepEqual(drafts.view('book', stored('a', 'updated')), { name: 'mine', content: 'edited', enabled: true });
  // An edit made while that save was in flight is newer, and the save that
  // captured the older version must not clear it.
  const second = drafts.edit('book', 'a', { name: 'later', content: 'typed during the save', enabled: false }, stored('a', 'updated'));
  drafts.saved('book', 'a', first);
  assert.equal(drafts.view('book', stored('a', 'updated')).name, 'later');
  drafts.saved('book', 'a', second);
  assert.equal(drafts.view('book', stored('a', 'updated')).name, 'updated');
  // Drafts are per entry and per world book, and an entry the book no longer
  // holds cannot be edited or saved at all.
  drafts.edit('book', 'b', { name: 'other entry', content: 'x', enabled: true }, stored('b', 'stored'));
  drafts.edit('another book', 'a', { name: 'other world', content: 'y', enabled: true }, stored('a', 'stored'));
  drafts.keep('book', ['a']);
  assert.equal(drafts.view('book', stored('b', 'stored')).name, 'stored');
  assert.equal(drafts.view('another book', stored('a', 'stored')).name, 'other world');
  drafts.drop('another book', 'a');
  assert.equal(drafts.view('another book', stored('a', 'stored')).name, 'stored');
  drafts.edit('book', 'a', { name: 'deleted book draft', content: 'old', enabled: true }, stored('a', 'stored'));
  drafts.edit('another book', 'a', { name: 'still exists', content: 'new', enabled: true }, stored('a', 'stored'));
  drafts.keepWorlds(['another book']);
  assert.equal(drafts.view('book', stored('a', 'recreated')).name, 'recreated');
  assert.equal(drafts.view('another book', stored('a', 'stored')).name, 'still exists');
});

test('world book draft follows external updates to fields the user did not edit', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const drafts = globalThis.createWorldbookDrafts();
  const original = { uid: 1, name: 'Old', content: 'old body', enabled: false };
  drafts.edit('Book', 1, { name: 'Mine', content: original.content, enabled: false }, original);
  const external = { ...original, content: 'new body' };
  assert.deepEqual(drafts.view('Book', external), { name: 'Mine', content: 'new body', enabled: false });
  drafts.edit('Book', 1, { name: 'Mine again', content: 'new body', enabled: false }, external);
  const newer = { ...external, content: 'newest body' };
  assert.deepEqual(drafts.view('Book', newer), { name: 'Mine again', content: 'newest body', enabled: false });
  assert.equal(drafts.pending('Book', 1).base.content, 'new body');
  const matched = { ...newer, name: 'Mine again' };
  drafts.edit('Book', 1, { name: 'Old', content: 'newest body', enabled: false }, matched);
  assert.equal(drafts.view('Book', matched).name, 'Old');
  assert.equal(drafts.pending('Book', 1).base.name, 'Mine again');
});

test('world book draft keeps an edit back to its old value after an external change', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const drafts = globalThis.createWorldbookDrafts();
  const original = { uid: 1, name: 'A', content: 'body', enabled: false };
  drafts.edit('Book', 1, { name: 'B', content: 'body', enabled: false }, original);
  const external = { ...original, name: 'C' };
  assert.equal(drafts.view('Book', external).name, 'B');
  drafts.edit('Book', 1, { name: 'A', content: 'body', enabled: false }, external);
  assert.equal(drafts.view('Book', external).name, 'A');
  assert.equal(drafts.pending('Book', 1).dirty.has('name'), true);
});

test('world book draft rebases an edit made while its previous save was pending', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const drafts = globalThis.createWorldbookDrafts();
  const original = { uid: 1, name: 'A', content: 'body', enabled: false };
  const first = drafts.edit('Book', 1, { name: 'B', content: 'body', enabled: false }, original);
  drafts.edit('Book', 1, { name: 'A', content: 'body', enabled: false }, original);
  assert.equal(drafts.saved('Book', 1, first), true);
  const persisted = { ...original, name: 'B' };
  assert.equal(drafts.view('Book', persisted).name, 'A');
  assert.deepEqual(drafts.pending('Book', 1).base, { name: 'B', content: 'body', enabled: false });
});

test('world book editor saves only edited fields and rejects a conflicting field', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function renderWorldbooks() {');
  const end = source.indexOf('\n  function renderRegexPanel()', start);
  assert.ok(start >= 0 && end > start);
  const elements = []; const errors = []; let writes = 0;
  const original = { uid: 1, name: 'Old', content: 'old body', enabled: false };
  let stored = { ...original };
  const container = { replaceChildren() {}, append() {} };
  const panel = { querySelector: selector => selector === 'summary' ? {} : container };
  const document = { querySelector: () => panel, createElement: tag => {
    const element = { tag, value: '', attributes: {}, setAttribute(key, value) { this.attributes[key] = value; },
      append() {}, add() {}, listeners: {}, addEventListener(type, listener) { this.listeners[type] = listener; } };
    elements.push(element); return element;
  } };
  const context = { document, Option: class {}, selectedWorldbook: 'Book', worldbookRenderSequence: 0,
    bootstrap: { labels: { worldbooks: 'Worldbooks', worldbookName: 'Book', newWorldbook: 'New',
      bindChatWorldbook: 'Bind', worldbookEntryName: 'Entry name', worldbookContent: 'Body',
      newWorldbookEntry: 'New entry', save: 'Save', delete: 'Delete', enabled: 'Enabled' } },
    worldbookDrafts: globalThis.createWorldbookDrafts(), fail: error => errors.push(error),
    worldbooks: { api: { getWorldbookNames: () => ['Book'], getWorldbook: async () => [{ ...stored }],
      getChatWorldbookName: () => '', updateWorldbookWith: async (_name, updater) => {
        writes++; const [updated] = await updater([{ ...stored }]); stored = updated;
      } } },
  };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderWorldbooks = renderWorldbooks;`, context);
  await context.renderWorldbooks();
  const save = elements.find(element => element.textContent === 'Save');
  await save.onclick();
  assert.equal(writes, 0);
  const label = elements.find(element => element.attributes['aria-label'] === 'Entry name');
  label.value = 'Mine'; label.listeners.input();
  stored = { ...stored, content: 'external body' };
  await save.onclick();
  assert.deepEqual(stored, { uid: 1, name: 'Mine', content: 'external body', enabled: false });
  assert.equal(errors.length, 0);
  label.value = 'Later'; label.listeners.input();
  stored = { ...stored, name: 'Someone else' };
  await save.onclick();
  assert.match(errors[0].message, /tavern_conflict/);
  assert.equal(stored.name, 'Someone else');
  await context.renderWorldbooks();
  const latestLabel = elements.filter(element => element.attributes['aria-label'] === 'Entry name').at(-1);
  assert.equal(latestLabel.value, 'Later');
  latestLabel.value = 'Mine'; latestLabel.listeners.input();
  assert.equal(context.worldbookDrafts.view('Book', stored).name, 'Mine');
  const latestSave = elements.filter(element => element.textContent === 'Save').at(-1);
  await latestSave.onclick();
  assert.match(errors[1].message, /tavern_conflict/);
  assert.equal(stored.name, 'Someone else');
});

test('world book editor keeps a later edit visible and savable after an earlier save', async () => {
  await import('../android/app/src/main/assets/tavern-host/worldbook_drafts.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function renderWorldbooks() {');
  const end = source.indexOf('\n  function renderRegexPanel()', start);
  assert.ok(start >= 0 && end > start);
  const gate = deferred(), elements = [], errors = [];
  let stored = { uid: 1, name: 'A', content: 'body', enabled: false }, saves = 0;
  const container = { replaceChildren() {}, append() {} };
  const panel = { querySelector: selector => selector === 'summary' ? {} : container };
  const document = { querySelector: () => panel, createElement: tag => {
    const element = { tag, value: '', attributes: {}, setAttribute(key, value) { this.attributes[key] = value; },
      append() {}, add() {}, listeners: {}, addEventListener(type, listener) { this.listeners[type] = listener; } };
    elements.push(element); return element;
  } };
  const context = { document, Option: class {}, selectedWorldbook: 'Book', worldbookRenderSequence: 0,
    bootstrap: { labels: { worldbooks: 'Worldbooks', worldbookName: 'Book', newWorldbook: 'New',
      bindChatWorldbook: 'Bind', worldbookEntryName: 'Entry name', worldbookContent: 'Body',
      newWorldbookEntry: 'New entry', save: 'Save', delete: 'Delete', enabled: 'Enabled' } },
    worldbookDrafts: globalThis.createWorldbookDrafts(), fail: error => errors.push(error),
    worldbooks: { api: { getWorldbookNames: () => ['Book'], getWorldbook: async () => [{ ...stored }],
      getChatWorldbookName: () => '', updateWorldbookWith: async (_name, updater) => {
        if (++saves === 1) await gate.promise;
        [stored] = await updater([{ ...stored }]);
      } } },
  };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderWorldbooks = renderWorldbooks;`, context);
  await context.renderWorldbooks();
  const label = () => elements.filter(element => element.attributes['aria-label'] === 'Entry name').at(-1);
  const save = () => elements.filter(element => element.textContent === 'Save').at(-1);
  label().value = 'B'; label().listeners.input();
  const first = save().onclick();
  label().value = 'A'; label().listeners.input();
  gate.resolve(); await first;
  assert.equal(stored.name, 'B');
  assert.equal(label().value, 'A');
  await save().onclick();
  assert.equal(stored.name, 'A');
  assert.deepEqual(errors, []);
});

test('creating a world book selects the submitted name after the input changes', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function renderWorldbooks() {');
  const end = source.indexOf('\n  function renderRegexPanel()', start);
  assert.ok(start >= 0 && end > start);
  const elements = []; const names = ['Existing']; const created = deferred(); const loaded = [];
  const container = { replaceChildren() {}, append() {} };
  const panel = { querySelector: selector => selector === 'summary' ? {} : container };
  const document = {
    querySelector: () => panel,
    createElement: tag => {
      const element = { tag, value: '', setAttribute() {}, append() {}, add() {} };
      elements.push(element); return element;
    },
  };
  const context = {
    document, Option: class {}, selectedWorldbook: 'Existing', worldbookRenderSequence: 0,
    bootstrap: { labels: { worldbooks: 'Worldbooks', worldbookName: 'Name', newWorldbook: 'New',
      bindChatWorldbook: 'Bind', newWorldbookEntry: 'Entry' } },
    worldbookDrafts: { keepWorlds() {}, keep() {} }, fail: assert.fail,
    worldbooks: { api: {
      getWorldbookNames: () => [...names],
      getWorldbook: async name => { loaded.push(name); return []; },
      getChatWorldbookName: () => '',
      createWorldbook: async name => { await created.promise; names.push(name); },
    } },
  };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderWorldbooks = renderWorldbooks;`, context);
  await context.renderWorldbooks();
  const input = elements.find(element => element.tag === 'input');
  const add = elements.find(element => element.textContent === 'New');
  input.value = 'Created';
  const saving = add.onclick();
  input.value = 'Existing';
  created.resolve();
  await saving;
  assert.equal(context.selectedWorldbook, 'Created');
  assert.deepEqual(loaded, ['Existing', 'Created']);
});

test('regex panel toggles the displayed rule identity', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function renderRegexPanel() {');
  const end = source.indexOf('\n  async function refreshRegexes()', start);
  assert.ok(start >= 0 && end > start);
  const elements = [], calls = [];
  const container = { replaceChildren() {}, append() {} };
  const panel = { querySelector: selector => selector === 'summary' ? {} : container };
  const context = { document: {
    querySelector: () => panel,
    createElement: tag => { const element = { tag, append() {} }; elements.push(element); return element; },
    createTextNode: value => value,
  }, bootstrap: { labels: { regexes: 'Regexes', character: 'Character' } },
  regexRuntime: { stores: () => ({ character: { owner: 'character:c', revision: 'r0', enabled: true,
    rules: [{ id: 'first', scriptName: 'First', disabled: false }, { id: 'second', scriptName: 'Second', disabled: false }] } }),
    setEnabled: (...args) => { calls.push(args); return Promise.resolve('r2'); },
    setRuleEnabled: (...args) => { calls.push(args); return Promise.resolve('r1'); } }, fail: assert.fail };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderRegexPanel = renderRegexPanel;`, context);
  context.renderRegexPanel();
  const toggles = elements.filter(element => element.tag === 'input');
  toggles[1].checked = false; toggles[1].onchange();
  assert.deepEqual(calls[0], ['character', 'first', false, 'character:c', 'r0']);
  await new Promise(resolve => setImmediate(resolve));
  toggles[1].checked = true; toggles[1].onchange();
  assert.deepEqual(calls[1], ['character', 'first', true, 'character:c', 'r1']);
  toggles[0].checked = false; toggles[0].onchange();
  assert.deepEqual(calls[2], ['character', false, 'character:c', 'r1']);
});

test('regex panel restores switches when a change is rejected', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function renderRegexPanel() {');
  const end = source.indexOf('\n  async function refreshRegexes()', start);
  const elements = [], errors = [];
  const container = { replaceChildren() {}, append() {} };
  const panel = { querySelector: selector => selector === 'summary' ? {} : container };
  const context = { document: {
    querySelector: () => panel,
    createElement: tag => { const element = { tag, append() {} }; elements.push(element); return element; },
    createTextNode: value => value,
  }, bootstrap: { labels: { regexes: 'Regexes', character: 'Character' } },
  regexRuntime: { stores: () => ({ character: { owner: 'character:c', revision: 'r0', enabled: true,
    rules: [{ id: 'rule', scriptName: 'Rule', disabled: false }] } }),
    setEnabled: async () => { throw new Error('scope rejected'); },
    setRuleEnabled: async () => { throw new Error('rule rejected'); } },
  fail: error => errors.push(error.message) };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderRegexPanel = renderRegexPanel;`, context);
  context.renderRegexPanel();
  const [scope, rule] = elements.filter(element => element.tag === 'input');
  scope.checked = false; scope.onchange();
  rule.checked = false; rule.onchange();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(scope.checked, true);
  assert.equal(rule.checked, true);
  assert.deepEqual(errors, ['scope rejected', 'rule rejected']);
});

test('message details button never borrows another message id before its panel refreshes', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function ensurePanel(index) {');
  const end = source.indexOf('\n  function refreshPanel(index) {', start);
  assert.ok(start >= 0 && end > start);
  const calls = [], elements = [];
  const bootstrap = { messages: [{ id: 'old', role: 'assistant', name: 'Old' }], labels: { messageDetails: 'Details' } };
  const context = { bootstrap, panels: new Map(), frontends: { append() {} },
    document: { createElement: tag => {
      const element = { tag, dataset: {}, style: {}, append() {}, setAttribute() {} };
      elements.push(element); return element;
    } }, estimateContent: () => 10, measureChrome() {},
    send: async (_method, args) => { calls.push(args.id); }, fail: assert.fail };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.ensurePanel = ensurePanel;`, context);
  const panel = context.ensurePanel(0);
  const details = elements.find(element => element.tag === 'button');
  bootstrap.messages[0] = { id: 'new', role: 'assistant', name: 'New' };
  await details.onclick();
  assert.deepEqual(calls, []);
  panel.dataset.messageId = 'new';
  await details.onclick();
  assert.deepEqual(calls, ['new']);
});

test('an existing message details button follows a locale refresh', () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function refreshPanel(index) {');
  const end = source.indexOf('\n  function preserveHeight(index) {', start);
  assert.ok(start >= 0 && end > start);
  const details = { title: 'Details', attributes: { 'aria-label': 'Details' },
    setAttribute(name, value) { this.attributes[name] = value; } };
  const name = { textContent: 'Alice' };
  const panel = { dataset: { messageId: 'm', role: 'assistant' },
    querySelector: selector => ({ strong: name, button: details })[selector] };
  const context = { bootstrap: { messages: [{ id: 'm', role: 'assistant', name: 'Alice' }],
    labels: { messageDetails: '消息详情' } }, ensurePanel: () => panel,
  materialized: new Set([0]), estimatePanelHeight: assert.fail, planner: { setEstimate: assert.fail },
  applyPlaceholder: assert.fail };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.refreshPanel = refreshPanel;`, context);
  context.refreshPanel(0);
  assert.equal(details.title, '消息详情');
  assert.equal(details.attributes['aria-label'], '消息详情');
});

test('a reclaimed message never remounts after its floor changes during teardown', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function remountMessage(messageId, panel, revision) {');
  const end = source.indexOf('\n  function panelSettled(panel) {', start);
  assert.ok(start >= 0 && end > start);
  const gate = deferred(), appended = [];
  const old = { id: 'old' }, revision = Symbol('render');
  const bootstrap = { messages: [old] };
  const content = { style: {}, replaceChildren() {}, append(...blocks) { appended.push(...blocks); } };
  const panel = { renderRevision: revision, isConnected: true, dataset: { messageId: 'old' } };
  const context = { bootstrap, closing: false, materialized: new Set([0]),
    renderCached: message => ({ blocks: [message.id] }), emitRendered: assert.fail,
    awaitReclaim: () => gate.promise, panelContent: () => content,
    renderBlocks: (_index, _message, blocks) => blocks, scheduleLayoutSync() {}, updateStatus() {} };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.remountMessage = remountMessage;`, context);
  const remount = context.remountMessage(0, panel, revision);
  bootstrap.messages[0] = { id: 'new' };
  gate.resolve(); await remount;
  assert.deepEqual(appended, []);
  await context.remountMessage(0, panel, revision);
  assert.deepEqual(appended, []);
});

test('an older message refresh skips floors removed while a listener was pending', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function refreshMessages(indices, mode, awaitListeners = true, source) {');
  const end = source.indexOf('\n  for (const event of', start);
  assert.ok(start >= 0 && end > start);
  let gate = deferred(); const seen = [];
  const bootstrap = { messages: [{ id: 'first' }, { id: 'second' }] };
  const context = { bootstrap, closing: false, materialized: new Set([0, 1]),
    refreshPanel: index => seen.push(bootstrap.messages[index].id),
    updateMessage: index => index === 0 ? gate.promise : Promise.resolve(),
    updateStatus() {}, planner: { reset() {} }, estimatePanelHeight() {}, fail: assert.fail };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.refreshMessages = refreshMessages;`, context);
  const refreshing = context.refreshMessages([0, 1], 'affected');
  bootstrap.messages.pop();
  gate.resolve();
  await refreshing;
  assert.deepEqual(seen, ['first']);
  gate = deferred();
  bootstrap.messages.push({ id: 'second' });
  const replaced = context.refreshMessages([0, 1], 'affected');
  bootstrap.messages[1] = { id: 'replacement' };
  gate.resolve(); await replaced;
  assert.deepEqual(seen, ['first', 'first']);
});

test('a render event waits for its panel to show the same message UUID', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function renderMessage(messageId) {');
  const end = source.indexOf('\n  function renderCached(', start);
  assert.ok(start >= 0 && end > start);
  const message = { id: 'new' }, panel = { dataset: { messageId: 'old' } }, mounted = [];
  const context = { bootstrap: { messages: [message] }, materialized: new Set([0]),
    panels: new Map([[0, panel]]), rendered: new Map(),
    mountMessage: async (_index, _panel, revision) => mounted.push(revision) };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderMessage = renderMessage;`, context);
  await context.renderMessage(0);
  assert.equal(mounted.length, 0);
  panel.dataset.messageId = 'new';
  await context.renderMessage(0);
  assert.equal(mounted.length, 1);
});

test('a generating placeholder does not evaluate display regexes before the completed text', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  async function mountRevision(messageId, panel, revision, message) {');
  const end = source.indexOf('\n  /// Builds the iframes for [blocks].', start);
  assert.ok(start >= 0 && end > start);
  const message = { id: 'm', text: '{{incvar::count}}', role: 'assistant', status: 'generating',
    swipe_id: 0, swipes: [''] };
  const bootstrap = { messages: [message], labels: { generating: 'Generating' } };
  const content = { style: {}, querySelectorAll: () => [], replaceChildren() {}, append() {} };
  const panel = { dataset: { role: 'assistant' }, isConnected: true };
  let evaluations = 0;
  const context = { bootstrap, closing: false, followNewMessages: false,
    materialized: new Set([0]), panelContent: () => content, beginUnload: assert.fail,
    regexRuntime: { render: () => { evaluations++; return 'rendered'; } },
    document: { createElement: () => ({ textContent: '' }) },
    scheduleLayoutSync() {}, updateStatus() {}, rendered: new Map(),
    send: async () => ({ blocks: [] }), variables: { sequence: () => 0 },
    renderBlocks: () => [] };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.mountRevision = mountRevision;`, context);
  panel.renderRevision = Symbol('waiting');
  await context.mountRevision(0, panel, panel.renderRevision, message);
  assert.equal(evaluations, 0);
  message.status = 'complete';
  panel.renderRevision = Symbol('complete');
  await context.mountRevision(0, panel, panel.renderRevision, message);
  assert.equal(evaluations, 1);
});

test('a reclaimed message cannot reuse markup after its active swipe changes', () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function renderCached(message, index) {');
  const end = source.indexOf('\n  function activate(index) {', start);
  assert.ok(start >= 0 && end > start);
  const message = { id: 'm', text: 'same text', role: 'assistant', status: 'complete', swipe_id: 0,
    swipes: ['same text', 'same text'] };
  const cached = { sequence: 0, text: 'same text', role: 'assistant', status: 'complete', swipe_id: 0,
    swipe_count: 2, depth: 0, blocks: ['old swipe'] };
  const context = { bootstrap: { messages: [message] }, variables: { sequence: () => 0 },
    rendered: new Map([['m', cached]]) };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderCached = renderCached;`, context);
  assert.equal(context.renderCached(message, 0), cached);
  message.swipe_id = 1;
  assert.equal(context.renderCached(message, 0), null);
  message.swipe_id = 0;
  message.swipes.push('third swipe');
  assert.equal(context.renderCached(message, 0), null);
});

test('a removed message iframe cannot write to a replacement at the same floor', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  const bootstrap = { messages: [{ id: 'old' }] }, writes = [];
  const window = { $: {} };
  const context = { window, bootstrap, applyPresentation() {}, wrapApi: value => value,
    variables: { bindFrame: () => ({}) }, api: { setChatMessages: async changes => writes.push(changes) },
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const frame = { name: 'TH-message--0--0', document: {}, frameElement: { dataset: {} }, addEventListener() {} };
  window.bindTavernFrame(frame);
  await frame.setChatMessages([{ message_id: 0, message: 'allowed' }]);
  bootstrap.messages[0] = { id: 'replacement' };
  await assert.rejects(async () => frame.setChatMessages([{ message_id: 0, message: 'stale' }]), /tavern_conflict/);
  await assert.rejects(async () => frame.TavernHelper.setChatMessages([{ message_id: 0, message: 'stale' }]), /tavern_conflict/);
  assert.throws(() => frame.getCurrentMessageId(), /tavern_conflict/);
  assert.equal(writes.length, 1);
  const replacement = { name: 'TH-message--0--0', document: {}, frameElement: { dataset: {} }, addEventListener() {} };
  window.bindTavernFrame(replacement);
  await replacement.setChatMessages([{ message_id: 0, message: 'current' }]);
  assert.equal(writes.length, 2);
});

test('a replaced iframe of the same message can write during pagehide but not afterward', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  const writes = [], unloading = new Map(), window = { $: {} };
  const context = { window, unloading, bootstrap: { messages: [{ id: 'same' }] },
    applyPresentation() {}, wrapApi: value => value, variables: { bindFrame: () => ({}) },
    api: { setChatMessages: async changes => writes.push(changes) },
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const element = { dataset: {}, isConnected: true };
  const frame = { name: 'TH-message--0--0', document: {}, frameElement: element, addEventListener() {} };
  window.bindTavernFrame(frame);
  unloading.set(element, Promise.resolve());
  element.isConnected = false;
  await frame.setChatMessages([{ message_id: 0, message: 'pagehide' }]);
  unloading.delete(element);
  await assert.rejects(async () => frame.setChatMessages([{ message_id: 0, message: 'stale' }]), /tavern_conflict/);
  await assert.rejects(async () => frame.TavernHelper.setChatMessages([{ message_id: 0, message: 'stale' }]), /tavern_conflict/);
  const replacement = { name: frame.name, document: {}, frameElement: { dataset: {}, isConnected: true }, addEventListener() {} };
  window.bindTavernFrame(replacement);
  await replacement.setChatMessages([{ message_id: 0, message: 'current' }]);
  assert.equal(writes.length, 2);
});

test('an async variable updater cannot commit after its message iframe unloads', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  const messages = [{ id: 'same' }], writes = [], entered = deferred(), release = deferred();
  const version = { owner: 'chat', scope: { type: 'chat' }, revision: 'r0', epoch: 'e' };
  const send = async (_method, args) => { writes.push(args); return { version: { ...version, revision: 'r1' } }; };
  const variables = globalThis.createTavernVariables({ chat: { version, variables_json: '{"count":0}' } },
    messages, send, assert.fail, lodash);
  const window = { $: {} };
  const context = { window, unloading: new Map(), bootstrap: { messages }, applyPresentation() {},
    wrapApi: value => value, variables, api: variables.api,
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const element = { dataset: {}, isConnected: true };
  const frame = { name: 'TH-message--0--0', document: {}, frameElement: element, addEventListener() {} };
  window.bindTavernFrame(frame);
  const updating = frame.updateVariablesWith(async value => {
    entered.resolve(); await release.promise; value.count = 1; return value;
  }, { type: 'chat' });
  await entered.promise;
  element.isConnected = false;
  release.resolve();
  await assert.rejects(updating, /tavern_conflict/);
  assert.equal(writes.length, 0);
  assert.equal(variables.api.getVariables({ type: 'chat' }).count, 0);
});

test('an async script updater cannot commit chat variables after its binding changes', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  await import('../android/app/src/main/assets/tavern-host/variables.js');
  const version = { owner: 'chat', scope: { type: 'chat' }, revision: 'r0', epoch: 'e' };
  const writes = [], entered = deferred(), release = deferred();
  const variables = globalThis.createTavernVariables({ chat: { version, variables_json: '{"count":0}' } },
    [], async (_method, args) => { writes.push(args); return { version: { ...version, revision: 'r1' } }; },
    assert.fail, lodash);
  let current = true;
  const script = variables.bindFrame('script', null, () => current);
  const updating = script.updateVariablesWith(async value => {
    entered.resolve(); await release.promise; value.count = 1; return value;
  }, { type: 'chat' });
  await entered.promise;
  current = false;
  release.resolve();
  await assert.rejects(updating, /tavern_conflict/);
  assert.equal(writes.length, 0);
  assert.equal(variables.api.getVariables({ type: 'chat' }).count, 0);
});

test('an async worldbook updater cannot save after its message iframe unloads', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  const entered = deferred(), release = deferred(), queued = deferred(), releaseQueue = deferred();
  let saves = 0, book = { name: 'Book', revision: 'r0', data: { entries: {} } };
  const metadata = { names: ['Book'], bindings: {} };
  const send = async (_method, { command }) => {
    if (command.type === 'get') return { result: structuredClone(book), metadata };
    assert.equal(command.type, 'save'); saves++;
    book = { name: 'Book', revision: `r${saves}`, data: command.data };
    return { result: { book: structuredClone(book), created: false }, metadata };
  };
  let orderedCalls = 0;
  const queue = { ensureReady() {}, enqueue: async operation => {
    if (++orderedCalls === 3) { queued.resolve(); await releaseQueue.promise; }
    return operation();
  } };
  const worldbooks = runtime().initializeWorldbooks({ epoch: 'e', worldbooks: metadata }, queue, send, () => {}, lodash);
  const messages = [{ id: 'same' }], window = { $: {} };
  const context = { window, unloading: new Map(), bootstrap: { messages }, applyPresentation() {},
    wrapApi: value => value, variables: { bindFrame: () => ({}) }, api: worldbooks.api, worldbooks,
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const element = { dataset: {}, isConnected: true };
  const frame = { name: 'TH-message--0--0', document: {}, frameElement: element, addEventListener() {} };
  window.bindTavernFrame(frame);
  const updating = frame.updateWorldbookWith('Book', async values => {
    entered.resolve(); await release.promise; return [...values, { content: 'late' }];
  });
  await entered.promise;
  element.isConnected = false;
  release.resolve();
  await assert.rejects(updating, /tavern_conflict/);
  assert.equal(saves, 0);
  const nextElement = { dataset: {}, isConnected: true };
  const replacement = { name: frame.name, document: {}, frameElement: nextElement, addEventListener() {} };
  window.bindTavernFrame(replacement);
  const queuedUpdate = replacement.updateWorldbookWith('Book', values => [...values, { content: 'queued' }]);
  await queued.promise;
  nextElement.isConnected = false;
  releaseQueue.resolve();
  await assert.rejects(queuedUpdate, /tavern_conflict/);
  assert.equal(saves, 0);
});

test('worldbook read-then-write APIs do not save after their iframe unloads', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  for (const method of ['replaceWorldbook', 'createWorldbookEntries', 'deleteWorldbookEntries',
    'createOrReplaceWorldbook', 'deleteWorldbook']) {
    const reading = deferred(), release = deferred();
    let writes = 0;
    const book = { name: 'Book', revision: 'r0', data: { entries: {} } };
    const metadata = { names: ['Book'], bindings: {} };
    const send = async (_method, { command }) => {
      if (command.type === 'get') { reading.resolve(); await release.promise; return { result: book, metadata }; }
      assert.ok(['save', 'delete'].includes(command.type)); writes++;
      return { result: command.type === 'delete' ? { deleted: true } :
        { book: { ...book, data: command.data }, created: false }, metadata };
    };
    const queue = { ensureReady() {}, enqueue: operation => operation() };
    const worldbooks = runtime().initializeWorldbooks({ epoch: 'e', worldbooks: metadata }, queue, send, () => {}, lodash);
    const window = { $: {} };
    const context = { window, unloading: new Map(), bootstrap: { messages: [{ id: 'same' }] },
      applyPresentation() {}, wrapApi: value => value, variables: { bindFrame: () => ({}) },
      api: worldbooks.api, worldbooks,
      KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
        iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
      stHost: { context: {} }, panels: new Map(), fail: assert.fail };
    runInNewContext(source.slice(start, end), context);
    const element = { dataset: {}, isConnected: true };
    const frame = { name: 'TH-message--0--0', document: {}, frameElement: element, addEventListener() {} };
    window.bindTavernFrame(frame);
    const pending = method === 'deleteWorldbook' ? frame.deleteWorldbook('Book')
      : method === 'deleteWorldbookEntries' ? frame.deleteWorldbookEntries('Book', () => true)
      : frame[method]('Book', [{ content: 'replacement' }]);
    await reading.promise;
    element.isConnected = false;
    release.resolve();
    await assert.rejects(pending, /tavern_conflict/, method);
    assert.equal(writes, 0, method);
  }
});

test('an async regex updater cannot save after its iframe becomes stale', async () => {
  const { createRequire } = await import('node:module');
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  const entered = deferred(), release = deferred(), writes = [];
  const queue = { ensureReady() {}, enqueue: operation => operation() };
  const regexRuntime = runtime().initializeRegexes({ epoch: 'e', messages: [], regexes: {
    global: { owner: 'global', revision: 'r0', enabled: true, rules: [] },
  } }, queue, async (_method, args) => { writes.push(args); return { global: { revision: 'r1' } }; },
  value => value, () => {}, lodash, () => ({}));
  const messages = [{ id: 'same' }], window = { $: {} };
  let scriptCurrent = true;
  const context = { window, unloading: new Map(), bootstrap: { messages }, applyPresentation() {},
    wrapApi: value => value, variables: { bindFrame: () => ({}) }, api: regexRuntime.api, regexRuntime,
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      isBoundScriptCurrent: () => scriptCurrent, iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const element = { dataset: {}, isConnected: true };
  const frame = { name: 'TH-message--0--0', document: {}, frameElement: element, addEventListener() {} };
  window.bindTavernFrame(frame);
  const updating = frame.updateTavernRegexesWith(async rules => {
    entered.resolve(); await release.promise; return rules;
  }, { type: 'global' });
  await entered.promise;
  element.isConnected = false;
  release.resolve();
  await assert.rejects(updating, /tavern_conflict/);
  assert.equal(writes.length, 0);
  assert.equal(regexRuntime.stores().global.revision, 'r0');
  const script = { name: 'TH-script--Name--s', document: {},
    frameElement: { dataset: { scriptId: 's' }, isConnected: true }, addEventListener() {} };
  window.bindTavernFrame(script);
  const scriptEntered = deferred(), scriptRelease = deferred();
  const scriptUpdate = script.updateTavernRegexesWith(async rules => {
    scriptEntered.resolve(); await scriptRelease.promise; return rules;
  }, { type: 'global' });
  await scriptEntered.promise;
  scriptCurrent = false;
  scriptRelease.resolve();
  await assert.rejects(scriptUpdate, /tavern_conflict/);
  assert.equal(writes.length, 0);
});

test('an old script iframe cannot write shared variables after its binding changes', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  window.bindTavernFrame = frame => {');
  const end = source.indexOf('  async function renderScripts() {', start);
  assert.ok(start >= 0 && end > start);
  let current = true; const writes = []; const window = { $: {} };
  const context = { window, bootstrap: { messages: [] }, applyPresentation() {}, wrapApi: value => value,
    variables: { bindFrame: () => ({}) }, api: { replaceVariables: value => writes.push(value) },
    KeveraRuntime: { bind: () => ({}), bindScripts: () => ({}), bindMacroLike: () => ({}),
      isBoundScriptCurrent: () => current, iframe_events: {}, tavern_events: {}, z: {}, YAML: {} },
    stHost: { context: {} }, panels: new Map(), fail: assert.fail };
  runInNewContext(source.slice(start, end), context);
  const frame = { name: 'TH-script--Name--s', document: {}, frameElement: { dataset: { scriptId: 's' } }, addEventListener() {} };
  window.bindTavernFrame(frame);
  frame.replaceVariables({ count: 1 }, { type: 'chat' });
  current = false;
  assert.throws(() => frame.replaceVariables({ count: 2 }, { type: 'chat' }), /tavern_conflict/);
  assert.throws(() => frame.TavernHelper.replaceVariables({ count: 3 }, { type: 'chat' }), /tavern_conflict/);
  assert.equal(writes.length, 1);
});

test('script panel toggle keeps its node identity across reorder and owner changes', () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function renderScriptPanel() {');
  const end = source.indexOf('\n  function openScriptEditor(', start);
  assert.ok(start >= 0 && end > start);
  const original = [{ type: 'script', id: 'a', name: 'A', enabled: true },
    { type: 'script', id: 'b', name: 'B', enabled: true }];
  let current = structuredClone(original), writes = 0;
  const errors = [], elements = [], opened = [];
  const editor = { children: [] };
  const panel = { querySelector: () => ({}) };
  const list = { replaceChildren() {}, append() {} };
  const document = { querySelector: selector => ({ '#scripts': panel, '#script-editor': editor, '#script-list': list })[selector],
    createElement: tag => { const element = { tag, append() {}, dataset: {} }; elements.push(element); return element; },
    createTextNode: text => text };
  const scripts = { stores: { character: { owner: 'character:first', enabled: true } } };
  const context = { document, scripts, openScriptEditor: (...args) => opened.push(args),
    bootstrap: { labels: { scripts: 'Scripts', character: 'Character', edit: 'Edit', newScript: 'New' } },
    window: { TavernHelper: { getScriptTrees: () => structuredClone(current), updateScriptTreesWith: updater => {
      writes++; current = updater(structuredClone(current));
    } } }, fail: error => errors.push(error) };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.renderScriptPanel = renderScriptPanel;`, context);
  context.renderScriptPanel();
  const toggles = elements.filter(element => element.tag === 'input');
  current.reverse();
  toggles[1].checked = false; toggles[1].onchange();
  assert.deepEqual(current.map(item => [item.id, item.enabled]), [['b', true], ['a', false]]);
  const oldStore = scripts.stores.character;
  scripts.stores.character = { owner: 'character:first', enabled: true };
  toggles[0].checked = false; toggles[0].onchange();
  assert.equal(oldStore.enabled, true);
  assert.match(errors[0].message, /tavern_conflict/);
  scripts.stores.character = { owner: 'character:second', enabled: true };
  toggles[2].checked = false; toggles[2].onchange();
  assert.equal(writes, 1);
  assert.match(errors[1].message, /tavern_conflict/);
  toggles[0].checked = false; toggles[0].onchange();
  elements.find(element => element.tag === 'button' && element.textContent === 'New').onclick();
  elements.find(element => element.tag === 'button' && element.textContent === 'Edit').onclick();
  assert.equal(oldStore.enabled, true);
  assert.equal(writes, 1);
  assert.equal(opened.length, 0);
  assert.equal(errors.length, 5);
});

test('a script save keeps edits typed while its persistence is pending', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const start = source.indexOf('  function openScriptEditor(scope, id) {');
  const end = source.indexOf('\n  const panels = new Map();', start);
  assert.ok(start >= 0 && end > start);
  const saved = deferred(); const children = []; const writes = []; const errors = []; let renders = 0;
  const scripts = { stores: { character: { owner: 'character:first' } } };
  let currentTree = [{ type: 'script', id: 'script', name: 'Original', content: 'source' }];
  const container = {
    replaceChildren() { children.length = 0; },
    append(...elements) { children.push(...elements); },
    contains(element) { return children.includes(element); },
  };
  const context = {
    document: {
      querySelector: () => container,
      createElement: tag => ({ tag, value: '', setAttribute() {} }),
    },
    window: { TavernHelper: {
      getScriptTrees: () => structuredClone(currentTree),
      updateScriptTreesWith: updater => { currentTree = updater(structuredClone(currentTree)); writes.push(structuredClone(currentTree)); },
    } },
    bootstrap: { labels: { scriptName: 'Name', scriptSource: 'Source', save: 'Save', cancel: 'Cancel' } },
    scripts, variables: { flush: () => saved.promise }, renderScriptPanel: () => renders++, fail: error => errors.push(error),
  };
  runInNewContext(`${source.slice(start, end)}\nglobalThis.openScriptEditor = openScriptEditor;`, context);
  context.openScriptEditor('character', 'script');
  const [name, , save] = children;
  name.value = 'Submitted';
  const saving = save.onclick();
  name.value = 'Later edit';
  saved.resolve();
  await saving;
  assert.equal(writes[0][0].name, 'Submitted');
  assert.equal(children.includes(save), true);
  assert.equal(name.value, 'Later edit');
  assert.equal(renders, 0);
  await save.onclick();
  assert.equal(writes[1][0].name, 'Later edit');
  assert.equal(children.length, 0);
  assert.equal(renders, 1);
  context.openScriptEditor('character', 'script');
  children[0].value = 'Old editor';
  scripts.stores.character = { owner: 'character:second' };
  await children[2].onclick();
  assert.equal(writes.length, 2);
  assert.match(errors[0].message, /tavern_conflict/);
  context.openScriptEditor('character', 'script');
  currentTree[0].content = 'external edit';
  children[0].value = 'Stale edit';
  await children[2].onclick();
  assert.equal(writes.length, 2);
  assert.match(errors[1].message, /tavern_conflict/);
});

test('script iframe removal stays in the save barrier until pagehide', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const helpers = source.slice(source.indexOf('const unloading = new Map();'), source.indexOf("window.addEventListener('message'"));
  const render = source.slice(source.indexOf('  async function renderScripts() {'), source.indexOf('\n  function renderScriptPanel()'));
  const frameWindow = new EventTarget(); const writes = [];
  frameWindow.addEventListener('pagehide', () => writes.push('queued'));
  const frame = { contentDocument: {}, contentWindow: frameWindow, remove() {} };
  const scriptFrames = new Map([['script', { frame, content: 'old', name: 'Old', scopeOwner: 'character' }]]);
  const context = {
    Map, Set, Promise, setTimeout, clearTimeout, closing: false, scriptFrames, scriptTeardown: Promise.resolve(),
    scripts: { enabledScripts: () => [] }, fail: assert.fail,
    variables: { flush: async () => {} },
    window: { TavernHelper: { getAllEnabledScriptButtons: () => ({}) } },
    document: { querySelector: () => ({ replaceChildren() {} }) }, renderScriptPanel() {},
  };
  runInNewContext(`${helpers}\n${render}\nglobalThis.renderScripts = renderScripts; globalThis.awaitReclaims = awaitReclaims;`, context);
  const rendering = context.renderScripts();
  let settled = false;
  const barrier = context.awaitReclaims().then(() => { settled = true; });
  await new Promise(resolve => setImmediate(resolve));
  const early = settled;
  frameWindow.dispatchEvent(new Event('pagehide'));
  await barrier;
  await rendering;
  assert.equal(early, false);
  assert.deepEqual(writes, ['queued']);
  assert.equal(scriptFrames.size, 0);

  const errors = [];
  context.fail = error => errors.push(error);
  context.setTimeout = callback => { queueMicrotask(callback); return 1; };
  context.clearTimeout = () => {};
  scriptFrames.set('expired', { frame: { contentDocument: {}, contentWindow: new EventTarget(), remove() {} },
    content: 'old', name: 'Expired', scopeOwner: 'character' });
  const expiredRender = context.renderScripts();
  await assert.rejects(context.awaitReclaims(), /tavern_iframe_unload_timeout/);
  await assert.rejects(expiredRender, /tavern_iframe_unload_timeout/);
  assert.equal(errors[0].message, 'tavern_iframe_unload_timeout');
});

test('replacement script iframe mounts after the old pagehide writes flush', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const helpers = source.slice(source.indexOf('const unloading = new Map();'), source.indexOf("window.addEventListener('message'"));
  const render = source.slice(source.indexOf('  async function renderScripts() {'), source.indexOf('\n  function renderScriptPanel()'));
  const order = []; const frameWindow = new EventTarget();
  frameWindow.addEventListener('pagehide', () => order.push('pagehide write'));
  const oldFrame = { contentDocument: {}, contentWindow: frameWindow, remove() {} };
  const scriptFrames = new Map([['script', { frame: oldFrame, content: 'old', name: 'Old', scopeOwner: 'character' }]]);
  const context = {
    Map, Set, Promise, setTimeout, clearTimeout, closing: false, scriptFrames, scriptTeardown: Promise.resolve(),
    scripts: { enabledScripts: () => [{ id: 'script', content: 'new', name: 'New', scopeOwner: 'character' }] },
    variables: { flush: async () => { order.push('flush'); } }, fail: assert.fail,
    KeveraRuntime: { createScriptDocument: () => 'document' }, location: { href: 'https://host/' },
    window: { TavernHelper: { getAllEnabledScriptButtons: () => ({}) } },
    document: {
      createElement: () => ({ dataset: {} }),
      querySelector: selector => selector === '#script-runtimes'
        ? { append() { order.push('append'); } } : { replaceChildren() {} },
    },
    renderScriptPanel() {},
  };
  runInNewContext(`${helpers}\n${render}\nglobalThis.renderScripts = renderScripts; globalThis.awaitReclaims = awaitReclaims;`, context);
  const rendering = Promise.resolve(context.renderScripts());
  const competing = Promise.resolve(context.renderScripts());
  await new Promise(resolve => setImmediate(resolve));
  const mountedBeforePagehide = order.includes('append');
  frameWindow.dispatchEvent(new Event('pagehide'));
  await Promise.all([rendering, competing]);
  await context.awaitReclaims();
  assert.equal(mountedBeforePagehide, false);
  assert.deepEqual(order, ['pagehide write', 'flush', 'append']);
});

test('script identities are checked again after waiting for iframe teardown', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const helpers = source.slice(source.indexOf('const unloading = new Map();'), source.indexOf("window.addEventListener('message'"));
  const render = source.slice(source.indexOf('  async function renderScripts() {'), source.indexOf('\n  function renderScriptPanel()'));
  const frameWindow = new EventTarget(); const mounted = [];
  const scriptFrames = new Map([['script', { frame: {
    contentDocument: {}, contentWindow: frameWindow, remove() {},
  }, content: 'old', name: 'Old', scopeOwner: 'character' }]]);
  const replacement = { id: 'script', content: 'new', name: 'New', scopeOwner: 'character' };
  let active = [replacement];
  const context = {
    Map, Set, Promise, setTimeout, clearTimeout, closing: false, scriptFrames, scriptTeardown: Promise.resolve(),
    scripts: { enabledScripts: () => active }, variables: { flush: async () => {} }, fail: assert.fail,
    KeveraRuntime: { createScriptDocument: () => 'document' }, location: { href: 'https://host/' },
    window: { TavernHelper: { getAllEnabledScriptButtons: () => ({}) } },
    document: {
      createElement: () => ({ dataset: {} }),
      querySelector: selector => selector === '#script-runtimes'
        ? { append(frame) { mounted.push(frame); } } : { replaceChildren() {} },
    },
    renderScriptPanel() {},
  };
  runInNewContext(`${helpers}\n${render}\nglobalThis.renderScripts = renderScripts;`, context);
  const rendering = context.renderScripts();
  active = [replacement, { ...replacement, name: 'Duplicate' }];
  frameWindow.dispatchEvent(new Event('pagehide'));
  await assert.rejects(rendering, /tavern_duplicate_script_identity/);
  assert.equal(mounted.length, 0);
});

test('replacement script iframe does not mount after its predecessor fails to unload', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const helpers = source.slice(source.indexOf('const unloading = new Map();'), source.indexOf("window.addEventListener('message'"));
  const render = source.slice(source.indexOf('  async function renderScripts() {'), source.indexOf('\n  function renderScriptPanel()'));
  const scriptFrames = new Map([['script', { frame: {
    contentDocument: {}, contentWindow: new EventTarget(), remove() {},
  }, content: 'old', name: 'Old', scopeOwner: 'character' }]]);
  const mounted = []; const errors = [];
  const context = {
    Map, Set, Promise, setTimeout: callback => { queueMicrotask(callback); return 1; }, clearTimeout() {},
    closing: false, scriptFrames, scriptTeardown: Promise.resolve(),
    scripts: { enabledScripts: () => [{ id: 'script', content: 'new', name: 'New', scopeOwner: 'character' }] },
    variables: { flush: async () => {} }, fail: error => errors.push(error),
    KeveraRuntime: { createScriptDocument: () => 'document' }, location: { href: 'https://host/' },
    window: { TavernHelper: { getAllEnabledScriptButtons: () => ({}) } },
    document: {
      createElement: () => ({ dataset: {} }),
      querySelector: selector => selector === '#script-runtimes'
        ? { append(frame) { mounted.push(frame); } } : { replaceChildren() {} },
    },
    renderScriptPanel() {},
  };
  runInNewContext(`${helpers}\n${render}\nglobalThis.renderScripts = renderScripts;`, context);
  await assert.rejects(context.renderScripts(), /tavern_iframe_unload_timeout/);
  assert.equal(mounted.length, 0);
  assert.equal(scriptFrames.size, 0);
  assert.equal(errors[0].message, 'tavern_iframe_unload_timeout');
});

test('concurrent snapshots cannot apply an older response after a newer one', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const bootstrap = { epoch: 'epoch', character_version: 'initial', helper_visible: true, locale: 'en',
    labels: { scriptSettings: 'Scripts' }, messages: [], variables: {}, regexes: {} };
  const snapshot = character_version => ({ epoch: 'epoch', character_version, locale: 'en',
    labels: { scriptSettings: 'Scripts' }, messages: [], variables: {}, regexes: {}, scripts: {},
    worldbooks: {}, host_settings: {}, presentation: {} });
  let requests = 0; const applied = [];
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: () => new Promise(resolve => {
      const index = requests++;
      setTimeout(() => resolve(snapshot(index === 0 ? 'old' : 'new')), index === 0 ? 20 : 0);
    }),
    projectionFields: ['character_version'], applyProjection: incoming => {
      applied.push(incoming.character_version); bootstrap.character_version = incoming.character_version;
    },
    panels: new Map(), materialized: new Set(), scriptFrames: new Map(), awaitReclaims: async () => {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) },
    messagesApi: { replaceSnapshot() {} }, updateDisplay() {},
    regexRuntime: { replaceSnapshots() {} }, rendered: new Map(), worldbooks: { replaceSnapshot() {} },
    KeveraRuntime: { initializeScripts: () => ({}), messageMacroState }, refreshScripts() {}, window: { _: {} },
    worldbookProjection: '{}', renderWorldbooks: async () => {}, renderRegexPanel() {},
    publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async () => {}, syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await Promise.all([context.refreshFromCore(), context.refreshFromCore()]);
  assert.equal(bootstrap.character_version, 'new');
  assert.deepEqual(applied.at(-1), 'new');
  let callback = false;
  await context.refreshFromCore(async () => { callback = true; await context.refreshFromCore(); });
  assert.equal(callback, true);
});

test('appending a message refreshes earlier floors whose display regex depth changed', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const message = id => ({ id, text: 'a', status: 'complete', name: 'Character', role: 'assistant', swipe_id: 0 });
  const bootstrap = { epoch: 'epoch', helper_visible: true, locale: 'en', labels: { scriptSettings: 'Scripts' },
    messages: [message('old')], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, messages: [message('old'), message('new')], scripts: {}, worldbooks: {},
    host_settings: {}, presentation: {} };
  const refreshed = [];
  const rendered = new Map([['old', { depth: 0 }]]);
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, projectionFields: [], applyProjection() {},
    panels: new Map(), materialized: new Set(), scriptFrames: new Map(), awaitReclaims: async () => {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) }, messagesApi: { replaceSnapshot: value => {
      bootstrap.messages.splice(0, bootstrap.messages.length, ...value.messages);
    } }, updateDisplay() {}, regexRuntime: { replaceSnapshots() {} }, rendered,
    worldbooks: { replaceSnapshot() {} }, KeveraRuntime: { initializeScripts: () => ({}), messageMacroState },
    refreshScripts() {}, window: { _: {} }, worldbookProjection: '{}', renderWorldbooks: async () => {},
    renderRegexPanel() {}, publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async indices => refreshed.push(Array.from(indices)), syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0, 1]]);
  assert.equal(rendered.size, 0);
});

test('changing the last message refreshes earlier floors that may display chat macros', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const message = (id, text) => ({ id, text, status: 'complete', name: 'Character', role: 'assistant',
    swipe_id: 0, swipes: [text] });
  const bootstrap = { epoch: 'e', helper_visible: true, locale: 'en', labels: { scriptSettings: 'Scripts' },
    messages: [message('old', '{{lastmessage}}'), message('last', 'before')], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, messages: [message('old', '{{lastmessage}}'), message('last', 'after')],
    scripts: {}, worldbooks: {}, host_settings: {}, presentation: {} };
  const refreshed = [];
  const rendered = new Map([['old', { blocks: ['before'] }]]);
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, projectionFields: [], applyProjection() {},
    panels: new Map(), materialized: new Set(), scriptFrames: new Map(), awaitReclaims: async () => {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) },
    messagesApi: { replaceSnapshot: value => bootstrap.messages.splice(0, bootstrap.messages.length, ...value.messages) },
    updateDisplay() {}, regexRuntime: { replaceSnapshots() {} }, rendered,
    worldbooks: { replaceSnapshot() {} }, KeveraRuntime: { initializeScripts: () => ({}), messageMacroState },
    refreshScripts() {}, window: { _: {} }, worldbookProjection: '{}', renderWorldbooks: async () => {},
    renderRegexPanel() {}, publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async indices => refreshed.push(Array.from(indices)), syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0, 1]]);
  assert.equal(rendered.size, 0);
  incoming.messages = [message('old', '{{lastmessage}}'),
    { ...message('swiped', 'after'), swipe_id: 1, swipes: ['after', 'after'] }];
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0, 1], [0, 1]]);
  incoming.messages = [message('old', 'edited {{lastmessage}}'),
    { ...message('swiped', 'after'), swipe_id: 1, swipes: ['after', 'after'] }];
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0, 1], [0, 1], [0]]);
});

test('failed trigger and render callbacks do not strand a changed message', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const message = text => ({ id: 'm', text, status: 'complete', name: 'Character', role: 'assistant',
    swipe_id: 0, swipes: [text] });
  const bootstrap = { epoch: 'e', helper_visible: true, locale: 'en', labels: { scriptSettings: 'Scripts' },
    messages: [message('old')], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, messages: [message('new')], scripts: {}, worldbooks: {},
    host_settings: {}, presentation: {} };
  const refreshed = [];
  let failRender = false;
  const panel = { __keRendered: true, querySelectorAll: () => [] };
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, projectionFields: [], applyProjection() {},
    panels: new Map([[0, panel]]), materialized: new Set([0]), scriptFrames: new Map(),
    awaitReclaims: async () => {}, preserveHeight() {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) },
    messagesApi: { replaceSnapshot: value => bootstrap.messages.splice(0, bootstrap.messages.length, ...value.messages) },
    updateDisplay() {}, regexRuntime: { replaceSnapshots() {} }, rendered: new Map(),
    worldbooks: { replaceSnapshot() {} }, KeveraRuntime: { initializeScripts: () => ({}), messageMacroState },
    refreshScripts() {}, window: { _: {} }, worldbookProjection: '{}', renderWorldbooks: async () => {},
    renderRegexPanel() {}, publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async indices => {
      refreshed.push(Array.from(indices));
      if (failRender) { failRender = false; throw new Error('render_failed'); }
    }, syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await assert.rejects(context.refreshFromCore(async () => { throw new Error('listener_failed'); }), /listener_failed/);
  assert.deepEqual(refreshed, [[0]]);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0], []]);
  incoming.messages = [message('newer')];
  failRender = true;
  await assert.rejects(context.refreshFromCore(), /render_failed/);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0], [], [0], [0]]);
});

test('a new swipe refreshes its visible floor even when the active text is unchanged', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const message = swipes => ({ id: 'm', text: 'same text', status: 'complete', name: 'Character',
    role: 'assistant', swipe_id: 0, swipes });
  const bootstrap = { epoch: 'e', helper_visible: true, locale: 'en', labels: { scriptSettings: 'Scripts' },
    messages: [message(['same text'])], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, messages: [message(['same text', 'other'])], scripts: {}, worldbooks: {},
    host_settings: {}, presentation: {} };
  const refreshed = [];
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, projectionFields: [], applyProjection() {},
    panels: new Map(), materialized: new Set(), scriptFrames: new Map(), awaitReclaims: async () => {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) },
    messagesApi: { replaceSnapshot: value => bootstrap.messages.splice(0, bootstrap.messages.length, ...value.messages) },
    updateDisplay() {}, regexRuntime: { replaceSnapshots() {} }, rendered: new Map(),
    worldbooks: { replaceSnapshot() {} }, KeveraRuntime: { initializeScripts: () => ({}), messageMacroState },
    refreshScripts() {}, window: { _: {} }, worldbookProjection: '{}', renderWorldbooks: async () => {},
    renderRegexPanel() {}, publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async indices => refreshed.push(Array.from(indices)), syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0]]);
});

test('an unchanged snapshot restarts a visible floor still waiting for its first render', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const message = () => ({ id: 'm', text: 'hello', status: 'complete', name: 'Character', role: 'assistant', swipe_id: 0 });
  const bootstrap = { epoch: 'e', helper_visible: true, locale: 'en', labels: { scriptSettings: 'Scripts' },
    messages: [message()], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, messages: [message()], scripts: {}, worldbooks: {}, host_settings: {}, presentation: {} };
  const refreshed = [];
  const panel = { __keRendered: false, querySelectorAll: () => [] };
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, projectionFields: [], applyProjection() {},
    panels: new Map([[0, panel]]), materialized: new Set([0]), scriptFrames: new Map(), awaitReclaims: async () => {},
    document: { documentElement: { lang: 'en' }, querySelectorAll: () => [],
      querySelector: () => ({ textContent: '' }) },
    messagesApi: { replaceSnapshot: value => bootstrap.messages.splice(0, bootstrap.messages.length, ...value.messages) },
    updateDisplay() {}, regexRuntime: { replaceSnapshots() {} }, rendered: new Map(), worldbooks: { replaceSnapshot() {} },
    KeveraRuntime: { initializeScripts: () => ({}), messageMacroState }, refreshScripts() {}, window: { _: {} },
    worldbookProjection: '{}', renderWorldbooks: async () => {}, renderRegexPanel() {},
    publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1, preserveHeight() {},
    refreshMessages: async indices => refreshed.push(Array.from(indices)), syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(refresh, context);
  await context.refreshFromCore();
  assert.deepEqual(refreshed, [[0]]);
});

test('a locale notification requests a fresh bootstrap snapshot', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const update = source.slice(source.indexOf('  updateDisplay = display => {'), source.indexOf('  updateDisplay(bootstrap);'));
  let refreshed = 0;
  const context = { updateDisplay: null, bootstrap: {}, control: Promise.resolve(),
    refreshFromCore: async () => { refreshed++; }, fail: assert.fail };
  runInNewContext(update, context);
  context.updateDisplay({ locale_changed: true });
  await context.control;
  assert.equal(refreshed, 1);
});

test('locale, budget and unbound book revision changes refresh the host projection', async () => {
  const source = readFileSync(new URL('../android/app/src/main/assets/tavern-host/host.js', import.meta.url), 'utf8');
  const projection = source.slice(source.indexOf('  const projectionFields = '), source.indexOf('  let refreshReady = '));
  const refresh = source.slice(source.indexOf('  const runRefreshFromCore = async (beforeRender, release) => {'),
    source.indexOf('  async function publishDisplayEnabled()'));
  const bootstrap = { epoch: 'epoch', helper_visible: true, locale: 'zh', host_budget: null, labels: { worldbooks: '世界书', scriptSettings: '脚本' },
    messages: [], variables: {}, regexes: {} };
  const incoming = { ...bootstrap, locale: 'en', host_budget: { max_prompt: 3840, max_context: 4096, max_response: 256 },
    labels: { worldbooks: 'Worldbooks', scriptSettings: 'Scripts' },
    scripts: {}, worldbooks: { names: ['Unbound'], catalog_versions: [['Unbound', 'r1']] }, host_settings: {}, presentation: {} };
  let worldbookRenders = 0;
  const document = { documentElement: { lang: 'zh' }, querySelectorAll: () => [],
    querySelector: () => ({ textContent: '' }) };
  const context = {
    bootstrap, refreshFromCore: null, refreshReady: Promise.resolve(), projectionVersion: 0, pendingMessageRefresh: new Set(),
    closing: false, triggersPending: () => 0,
    variables: { flush: async () => {}, sequence: () => 0, replaceSnapshots() {}, attachScripts() {} },
    stHost: { sequence: () => 0, replaceSnapshot() {} }, stChat: { hasPendingWrites: () => false },
    send: async () => incoming, panels: new Map(), materialized: new Set(), scriptFrames: new Map(),
    awaitReclaims: async () => {}, document, messagesApi: { replaceSnapshot() {} }, updateDisplay() {},
    regexRuntime: { replaceSnapshots() {} }, rendered: new Map(), worldbooks: { replaceSnapshot() {} },
    KeveraRuntime: { initializeScripts: () => ({}), messageMacroState }, refreshScripts() {}, window: { _: {} },
    worldbookProjection: '{}', renderWorldbooks: async () => { worldbookRenders++; }, renderRegexPanel() {},
    publishDisplayEnabled: async () => {}, renderScripts: async () => {},
    planner: { invalidate() {}, reset() {} }, estimatePanelHeight: () => 1,
    refreshMessages: async () => {}, syncWindow() {}, scheduleLayoutSync() {},
    followNewMessages: false, following: false,
  };
  runInNewContext(`${projection}\n${refresh}`, context);
  await context.refreshFromCore();
  assert.equal(bootstrap.locale, 'en');
  assert.equal(bootstrap.host_budget.max_context, 4096);
  assert.equal(document.documentElement.lang, 'en');
  assert.equal(worldbookRenders, 1);
  incoming.worldbooks = { ...incoming.worldbooks, catalog_versions: [['Unbound', 'r2']] };
  await context.refreshFromCore();
  assert.equal(worldbookRenders, 2);
});
