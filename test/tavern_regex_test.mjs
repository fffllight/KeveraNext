import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { createRequire } from 'node:module';
import { getRegexedString, assertWebRegexSourceSafe } from '../tavern/upstream/st/regex.js';
import { evaluateClassicMacros } from '../tavern/upstream/st/macros.js';
import '../android/app/src/main/assets/tavern-host/variables.js';

const rule = (value = {}) => ({ id: 'r', scriptName: 'Rule', findRegex: '/a/g', replaceString: 'b', disabled: false, placement: [2],
  markdownOnly: true, promptOnly: false, trimStrings: [], minDepth: null, maxDepth: null, substituteRegex: 0, runOnEdit: false, ...value });
const plain = text => text;
// Shapes whose repeated atom is a group: `{n,}` with an open upper bound must read as
// repetition exactly like `+`/`*`, otherwise the nested/ambiguous guard misses them.
const openRepeatedUnsafe = [
  '(a+){1,}', '(a+){0,}', '(a*){1,}', '(a*){0,}', '(?:A|AA){1,}', '(?:A|AA){0,}',
];
const loadRuntime = () => {
  const context = { window: new EventTarget(), Event, EventTarget, TextEncoder, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  return context.KeveraRuntime;
};

test('a live script keeps its macro when an earlier registrant unloads', () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const jquery = frame => ({ on: (name, listener) => frame.addEventListener(name, listener) });
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} }, queue,
    assert.fail, plain, assert.fail, lodash, jquery);
  const first = new EventTarget();
  const second = new EventTarget();
  runtime.bindMacroLike(first).registerMacroLike(/\{\{shared\}\}/g, () => 'first');
  runtime.bindMacroLike(second).registerMacroLike(/\{\{shared\}\}/g, () => 'second');
  const expand = () => regexes.api.formatAsTavernRegexedString('{{shared}}', 'ai_output', 'display');
  assert.equal(expand(), 'first');
  first.dispatchEvent(new Event('pagehide'));
  assert.equal(expand(), 'second');
  second.dispatchEvent(new Event('pagehide'));
  assert.equal(expand(), '{{shared}}');
});

test('ST regex destination, depth, lookbehind and callback capture semantics are retained', () => {
  const rules = [rule({ findRegex: '/(?<=a+)(?<letter>b)/g', replaceString: '$<letter>:$1:{{match}}:$&', trimStrings: ['b'], minDepth: 1, maxDepth: 2 })];
  assert.equal(getRegexedString('aaab', rules, 2, { isMarkdown: true, depth: 1 }, plain), 'aaa:::$&');
  assert.equal(getRegexedString('aaab', rules, 2, { isMarkdown: true, depth: 0 }, plain), 'aaab');
  assert.equal(getRegexedString('aaab', rules, 2, { isMarkdown: true, isEdit: true }, plain), 'aaab');
  assert.equal(getRegexedString('aaab', rules, 2, { isPrompt: true, depth: 1 }, plain), 'aaab');
  assert.equal(getRegexedString('a', [rule({ markdownOnly: false })], 2, {}, plain), 'b');
  assert.equal(getRegexedString('a', [rule({ markdownOnly: false })], 2, { isMarkdown: true }, plain), 'a');
  assert.throws(() => getRegexedString('x', [rule({ findRegex: '/[/' })], 2, { isMarkdown: true }, plain), /tavern_invalid_regex/);
  const substitute = (text, _overrides, post) => evaluateClassicMacros(text, { char: 'a.b' }, { chat: {}, global: {} }, post).text;
  assert.equal(getRegexedString('a.b axb', [rule({ findRegex: '/{{char}}/g', replaceString: 'OK', substituteRegex: 2 })], 2, { isMarkdown: true }, substitute), 'OK axb');
  assert.equal(getRegexedString('😀', [rule({ findRegex: '/./g', replaceString: 'x' })], 2, { isMarkdown: true }, plain), 'xx');
  assert.equal(getRegexedString('😀', [rule({ findRegex: '/./gu', replaceString: 'x' })], 2, { isMarkdown: true }, plain), 'x');
  assert.throws(() => getRegexedString(`${'A'.repeat(38)}!`, [rule({
    findRegex: '/^(?:A|AA)+$/',
  })], 2, { isMarkdown: true }, plain), /tavern_unsafe_regex: r/);
  assert.throws(() => getRegexedString(`${'a'.repeat(40)}!`, [rule({
    findRegex: '/^(a+)+$/',
  })], 2, { isMarkdown: true }, plain), /tavern_unsafe_regex: r/);
  assert.equal(getRegexedString('catdogcat', [rule({
    findRegex: '/^(?:cat|dog)+$/', replaceString: 'safe',
  })], 2, { isMarkdown: true }, plain), 'safe');
});

test('character override applies while expanding regex find and replacement macros', () => {
  const substitute = (text, overrides = {}, post) => evaluateClassicMacros(text,
    { char: 'Default', ...overrides }, { chat: {}, global: {} }, post).text;
  const options = { isMarkdown: true, characterOverride: 'Other' };
  assert.equal(getRegexedString('Other', [rule({ findRegex: '/{{char}}/', replaceString: '{{char}}!', substituteRegex: 1 })],
    2, options, substitute), 'Other!');
  assert.equal(getRegexedString('Other', [rule({ findRegex: '/{{char}}/', replaceString: '{{char}}!', substituteRegex: 2 })],
    2, options, substitute), 'Other!');
});

test('public regex APIs share versioned rules, ordered scopes and actual variable macro formatting', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const messages = [{ id: 'm', text: 'a', role: 'assistant', swipes: ['a'], swipe_id: 0 }];
  const versions = Object.fromEntries(['chat', 'global', 'message:m'].map(key => [key, {
    variables_json: JSON.stringify({ state: { a: 1, $hidden: 2, nested: { b: 3, $temp: 4 } } }),
    version: { revision: 'v', scope: { type: key }, epoch: 'e' },
  }]));
  const writes = []; let refreshed = 0;
  const send = async (method, args) => {
    assert.equal(method, 'replaceRegexes'); writes.push(JSON.parse(JSON.stringify(args)));
    return Object.fromEntries(args.changes.map(change => [change.scope, { revision: `r${writes.length}` }]));
  };
  const queue = globalThis.createTavernVariables(versions, messages, send, assert.fail, lodash);
  const bootstrap = { epoch: 'e', messages, macro_environment: { char: 'Character', user: 'User' }, labels: { unnamedRegex: 'Unnamed' }, regexes: {
    global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule()] },
    preset: { owner: 'preset:p', revision: 'r0', enabled: true, rules: [rule({ id: 'p', findRegex: '/b/g', replaceString: 'c' })] },
    character: { owner: 'character:c', revision: 'r0', enabled: true, rules: [rule({ id: 'c', findRegex: '/c/g', replaceString: 'd' })] },
  } };
  const macros = runtime.createMacros(bootstrap, queue, send);
  const regexes = runtime.initializeRegexes(bootstrap, queue, send, macros.substitute, () => { refreshed++; }, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'd');
  assert.throws(() => regexes.api.formatAsTavernRegexedString('a', 'toString', 'display'), /tavern_invalid_regex_options/);
  assert.throws(() => regexes.api.formatAsTavernRegexedString('a', '__proto__', 'display'), /tavern_invalid_regex_options/);
  assert.equal(regexes.api.getTavernRegexes().length, 2); // Deprecated default excludes preset.
  const converted = regexes.api.getTavernRegexes({ type: 'global' }); converted[0].replace_string = 'e';
  const saving = regexes.api.replaceTavernRegexes(converted, { type: 'global' });
  assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'e');
  converted[0].replace_string = 'caller mutation';
  await saving;
  assert.equal(writes[0].changes[0].rules[0].replaceString, 'e');
  assert.equal(writes[0].changes[0].revision, 'r0');
  await assert.rejects(regexes.api.replaceTavernRegexes([
    { ...regexes.api.getTavernRegexes({ type: 'preset' })[0], scope: 'preset' },
  ]), /tavern_invalid_regex_options/);
  assert.equal(writes.length, 1);
  await assert.rejects(regexes.api.replaceTavernRegexes([{
    ...regexes.api.getTavernRegexes({ type: 'global' })[0],
    find_regex: '/^(?:A|AA)+$/',
  }], { type: 'global' }), /tavern_unsafe_regex: r/);
  assert.equal(writes.length, 1);
  assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'e');
  await regexes.setEnabled('global', false, 'global');
  assert.equal(writes[1].changes[0].revision, 'r1');
  assert.equal(refreshed, 2);
  await regexes.setEnabled('preset', false, 'preset:p');
  await regexes.setEnabled('character', false, 'character:c');
  const formatted = regexes.api.formatAsTavernRegexedString('{{get_message_variable::state}}', 'ai_output', 'display');
  assert.deepEqual(JSON.parse(formatted), { a: 1, nested: { b: 3 } });
  assert.equal(regexes.api.formatAsTavernRegexedString('  {{format_chat_variable::state}}', 'ai_output', 'display'), '  a: 1\n  nested:\n    b: 3');
  assert.equal(queue.api.getVariables().state.$hidden, 2);
  assert.equal(regexes.api.formatAsTavernRegexedString('{{frontendValue}}', 'ai_output', 'display'), '{{frontendValue}}');
  assert.equal(regexes.api.formatAsTavernRegexedString('{{char}}/{{group}}', 'ai_output', 'display', { character_name: 'Override' }), 'Override/Override');
  assert.throws(() => regexes.api.getTavernRegexes({ type: 'character', name: 'Other' }), /tavern_unsupported/);

  const frame = new EventTarget(); frame.name = 'macro-callback';
  const events = runtime.bind(frame); const order = [];
  const custom = runtime.bindMacroLike(frame).registerMacroLike(/\{\{custom\}\}/g, context => {
    order.push(`macro:${context.role}`); return 'custom-result';
  });
  events.eventOn(runtime.tavern_events.GENERATION_AFTER_COMMANDS, (type, options, dryRun) => {
    assert.equal(type, 'normal'); assert.equal(dryRun, false); assert.deepEqual(Object.keys(options), []); order.push('commands');
  });
  events.eventMakeFirst(runtime.tavern_events.GENERATE_AFTER_DATA, (data, dryRun) => {
    assert.equal(dryRun, false); order.push('first');
    data.prompt[0].content.push({type:'text',text:'{{custom}}'});
  });
  let release; const gate = new Promise(resolve => { release = resolve; });
  events.eventOn(runtime.tavern_events.GENERATE_AFTER_DATA, async data => {
    order.push('waiting'); await gate;
    data.prompt.push({role:'user',content:'listener-added'}); order.push('last');
  });
  let submitted;
  const engine = runtime.createGenerations(async (method, args) => {
    if (method === 'generate') { assert.equal(args.prompt_hook, true); return; }
    assert.equal(method, 'completePrompt');
    submitted = JSON.parse(JSON.stringify(args)); order.push('submitted');
  }, queue.flush, 'e', assert.fail, async input => input,
    async (_input, _order, _stopped, dispatch) => dispatch());
  const request = engine.api.generateRaw({generation_id:'hook',ordered_prompts:[],user_input:'input'});
  await new Promise(resolve => setImmediate(resolve));
  engine.onEvent({type:'prompt',generation_id:'hook',request_id:'request-identity',data:{prompt:[{
    role:'assistant',content:[{type:'text',text:'{{get_chat_variable::state}}'},{type:'text',text:'  {{format_message_variable::state}}'}],
  }]}});
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(submitted, undefined); assert.deepEqual(order, ['commands','first','macro:assistant','waiting']);
  release(); await new Promise(resolve => setImmediate(resolve));
  assert.equal(submitted.request_id, 'request-identity');
  assert.deepEqual(JSON.parse(submitted.data.prompt[0].content[0].text), {a:1,nested:{b:3}});
  assert.equal(submitted.data.prompt[0].content[1].text, '  a: 1\n  nested:\n    b: 3');
  assert.equal(submitted.data.prompt[0].content[2].text, 'custom-result');
  assert.equal(submitted.data.prompt[1].content, 'listener-added');
  engine.onEvent({type:'started',generation_id:'hook'});
  engine.onEvent({type:'completed',generation_id:'hook',text:'reply'});
  assert.equal(await request, 'reply');
  assert.deepEqual(order, ['commands','first','macro:assistant','waiting','last','submitted']);
  custom.unregister(); frame.dispatchEvent(new Event('pagehide'));
});

test('a stale regex toggle follows its rule id after reorder and refuses a new owner', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = { ensureReady() {}, enqueue: work => work() };
  const writes = [];
  const bootstrap = { epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' }, regexes: {
    character: { owner: 'character:first', revision: 'r0', enabled: true, rules: [rule({ id: 'a' }), rule({ id: 'b' })] },
  } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    writes.push(structuredClone(args.changes[0]));
    return { character: { revision: `r${writes.length}` } };
  }, plain, () => {}, lodash, () => ({}));
  const reordered = regexes.api.getTavernRegexes({ type: 'character' }).reverse();
  await regexes.api.replaceTavernRegexes(reordered, { type: 'character' });
  assert.equal(await regexes.setRuleEnabled('character', 'a', false, 'character:first'), 'r2');
  assert.deepEqual(writes[1].rules.map(item => [item.id, item.disabled]), [['b', false], ['a', true]]);
  regexes.replaceSnapshots({ character: { owner: 'character:first', revision: 'external', enabled: true,
    rules: [rule({ id: 'a' })] } });
  await assert.rejects(regexes.setRuleEnabled('character', 'a', false, 'character:first', 'r2'), /tavern_conflict/);
  await assert.rejects(regexes.setEnabled('character', false, 'character:first', 'r2'), /tavern_conflict/);
  regexes.replaceSnapshots({ character: { owner: 'character:second', revision: 'r0', enabled: true,
    rules: [rule({ id: 'a' })] } });
  await assert.rejects(regexes.setRuleEnabled('character', 'a', false, 'character:first'), /tavern_conflict/);
  await assert.rejects(regexes.setEnabled('character', false, 'character:first'), /tavern_conflict/);
  assert.equal(writes.length, 2);
});

test('editing a regex through the public API preserves imported fields it cannot edit', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); const writes = [];
  const send = async (_method, args) => {
    writes.push(structuredClone(args));
    return { global: { revision: 'r1' } };
  };
  const queue = createTavernVariables({}, [], send, assert.fail, lodash);
  const bootstrap = { epoch: 'e', messages: [], regexes: { global: {
    owner: 'global', revision: 'r0', enabled: true,
    rules: [rule({ findRegex: '/{{char}}/g', replaceString: 'X', substituteRegex: 2,
      placement: [2, 77], futureField: { keep: true } })],
  } } };
  const substitute = (text, _options, post = value => value) => text.replaceAll('{{char}}', post('a.b'));
  const regexes = runtime.initializeRegexes(bootstrap, queue, send, substitute, () => {}, lodash, () => {});
  const format = () => regexes.api.formatAsTavernRegexedString('a.b axb', 'ai_output', 'display');
  assert.equal(format(), 'X axb');
  const edited = regexes.api.getTavernRegexes({ type: 'global' });
  edited[0].replace_string = 'Y';
  await regexes.api.replaceTavernRegexes(edited, { type: 'global' });
  assert.equal(writes[0].changes[0].rules[0].substituteRegex, 2);
  assert.deepEqual(writes[0].changes[0].rules[0].futureField, { keep: true });
  assert.deepEqual(writes[0].changes[0].rules[0].placement, [2, 77]);
  assert.equal(format(), 'Y axb');
  const defaultView = regexes.api.getTavernRegexes();
  defaultView[0].replace_string = 'Z';
  await regexes.api.replaceTavernRegexes(defaultView);
  assert.equal(writes[1].changes[0].rules[0].substituteRegex, 2);
  assert.deepEqual(writes[1].changes[0].rules[0].futureField, { keep: true });
  assert.deepEqual(writes[1].changes[0].rules[0].placement, [2, 77]);
  assert.equal(format(), 'Z axb');
});

test('moving a regex between scopes preserves imported fields it cannot edit', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const bootstrap = { epoch: 'e', messages: [], regexes: {
    global: { owner: 'global', revision: 'r0', enabled: true,
      rules: [rule({ substituteRegex: 2, placement: [2, 77], futureField: { keep: true } })] },
    character: { owner: 'character:c', revision: 'r0', enabled: true, rules: [] },
  } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    writes.push(structuredClone(args));
    return { global: { revision: 'r1' }, character: { revision: 'r1' } };
  }, plain, () => {}, lodash, () => {});
  const moved = regexes.api.getTavernRegexes();
  moved[0].scope = 'character';
  await regexes.api.replaceTavernRegexes(moved);
  const saved = writes[0].changes.find(change => change.scope === 'character').rules[0];
  assert.equal(saved.substituteRegex, 2);
  assert.deepEqual(saved.placement, [2, 77]);
  assert.deepEqual(saved.futureField, { keep: true });
});

test('a scoped regex replacement keeps rules without per-rule scope', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const bootstrap = { epoch:'e', messages:[], regexes:{ global:{
    owner:'global', revision:'r0', enabled:true, rules:[rule()],
  } } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    writes.push(structuredClone(args)); return { global:{revision:'r1'} };
  }, plain, () => {}, lodash, () => {});
  const rules = regexes.api.getTavernRegexes({type:'global'});
  rules[0].replace_string = 'changed';
  await regexes.api.replaceTavernRegexes(rules, {scope:'global'});
  assert.equal(writes[0].changes[0].rules[0].replaceString, 'changed');
  assert.equal(regexes.api.getTavernRegexes({type:'global'})[0].replace_string, 'changed');
});

test('an async regex updater cannot overwrite rules changed while it waited', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); const writes = [];
  const queue = createTavernVariables({}, [], assert.fail, assert.fail, lodash);
  const bootstrap = { epoch: 'e', messages: [], regexes: { global: {
    owner: 'global', revision: 'r0', enabled: true, rules: [rule()],
  } } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    writes.push(structuredClone(args)); return { global: { revision: `r${writes.length}` } };
  }, plain, () => {}, lodash, () => {});
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = regexes.api.updateTavernRegexesWith(async rules => {
    rules[0].replace_string = 'stale';
    await gate;
    return rules;
  }, { type: 'global' });
  const latest = regexes.api.getTavernRegexes({ type: 'global' });
  latest[0].replace_string = 'latest';
  await regexes.api.replaceTavernRegexes(latest, { type: 'global' });
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(regexes.api.getTavernRegexes({ type: 'global' })[0].replace_string, 'latest');
  assert.equal(writes.length, 1);
});

test('an async regex updater cannot write into a newly selected character with identical rules', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); const writes = [];
  const queue = { ensureReady() {}, enqueue: work => work() };
  const rules = [rule()];
  const bootstrap = { epoch: 'e', messages: [], regexes: { character: {
    owner: 'character:old', revision: 'r0', enabled: true, rules,
  } } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    writes.push(structuredClone(args)); return { character: { revision: 'r1' } };
  }, plain, () => {}, lodash, () => {});
  let release; const gate = new Promise(resolve => { release = resolve; });
  const stale = regexes.api.updateTavernRegexesWith(async current => {
    current[0].replace_string = 'stale';
    await gate;
    return current;
  }, { type: 'character' });
  regexes.replaceSnapshots({ character: { owner: 'character:new', revision: 'r0', enabled: true, rules } });
  release();
  await assert.rejects(stale, /tavern_conflict/);
  assert.equal(regexes.api.getTavernRegexes({ type: 'character' })[0].replace_string, 'b');
  assert.equal(writes.length, 0);
});

test('saving an unnamed regex does not mutate the caller rule', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime(); let saved;
  const queue = { ensureReady() {}, enqueue: work => work() };
  const bootstrap = { epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' }, regexes: { global: {
    owner: 'global', revision: 'r0', enabled: true, rules: [],
  } } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async (_method, args) => {
    saved = args.changes[0].rules[0]; return { global: { revision: 'r1' } };
  }, plain, () => {}, lodash, () => {});
  const unnamed = Object.freeze({ id: 'new', script_name: '', enabled: true, find_regex: '/a/g', replace_string: 'b',
    source: { ai_output: true }, destination: { display: true }, trim_strings: [] });
  await regexes.api.replaceTavernRegexes([unnamed], { type: 'global' });
  assert.equal(unnamed.script_name, '');
  assert.equal(saved.scriptName, 'Unnamed-new');
});

test('regex updater returns the normalized rules that were saved', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = { ensureReady() {}, enqueue: work => work() };
  const bootstrap = { epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' }, regexes: { global: {
    owner: 'global', revision: 'r0', enabled: true, rules: [],
  } } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, async () => ({ global: { revision: 'r1' } }),
    plain, () => {}, lodash, () => {});
  const added = { id: 'new', script_name: '', enabled: true, find_regex: '/a/g', replace_string: 'b',
    source: { ai_output: true }, destination: { display: true }, trim_strings: [] };
  const result = await regexes.api.updateTavernRegexesWith(rules => [...rules, added], { type: 'global' });
  assert.equal(result[0].script_name, 'Unnamed-new');
  assert.equal(regexes.api.getTavernRegexes({ type: 'global' })[0].script_name, result[0].script_name);
  assert.equal(added.script_name, '');
});

test('duplicate regex identities reject before poisoning the shared queue', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const calls = []; const errors = [];
  const send = async (_method, args) => {
    calls.push(args);
    const ids = args.changes[0].rules.map(item => item.id);
    if (new Set(ids).size !== ids.length) throw new Error('invalid_input: duplicate regex identity');
    return { global: { revision: 'r1' } };
  };
  const queue = createTavernVariables({}, [], send, error => errors.push(error), lodash);
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' },
    regexes: { global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule({ id: 'original' })] } } },
  queue, send, plain, () => {}, lodash, () => {});
  const original = regexes.api.getTavernRegexes({ type: 'global' })[0];
  await assert.rejects(regexes.api.replaceTavernRegexes([original, { ...original }], { type: 'global' }),
    /tavern_invalid_regex_options/);
  await assert.rejects(regexes.api.replaceTavernRegexes([{ ...original, id: undefined }], { type: 'global' }),
    /tavern_invalid_regex_options/);
  assert.equal(calls.length, 0);
  assert.equal(errors.length, 0);
  assert.equal(regexes.api.getTavernRegexes({ type: 'global' }).length, 1);
  await regexes.api.replaceTavernRegexes([{ ...original, replace_string: 'updated' }], { type: 'global' });
  await queue.flush();
  assert.equal(calls.length, 1);
  assert.equal(regexes.api.getTavernRegexes({ type: 'global' })[0].replace_string, 'updated');
});

test('oversized regex rules reject before poisoning the shared queue', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  let calls = 0;
  const errors = [];
  const send = async (_method, args) => {
    calls++;
    if (Buffer.byteLength(JSON.stringify(args.changes)) > 10 * 1024 * 1024) {
      throw new Error('invalid_input: regex settings exceed size limit');
    }
    return Object.fromEntries(args.changes.map(change => [change.scope, { revision: 'r1' }]));
  };
  const queue = createTavernVariables({}, [], send, error => errors.push(error), lodash);
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' },
    regexes: {
      global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule({ id: 'global' })] },
      character: { owner: 'character:c', revision: 'r0', enabled: true, rules: [rule({ id: 'character' })] },
    } },
  queue, send, plain, () => {}, lodash, () => {});
  const original = regexes.api.getTavernRegexes({ type: 'global' })[0];
  const oversized = { ...original, replace_string: '界'.repeat(4 * 1024 * 1024) };
  await assert.rejects(regexes.api.replaceTavernRegexes([oversized], { type: 'global' }),
    /tavern_invalid_regex_options/);
  const combined = regexes.api.getTavernRegexes().map(item => ({
    ...item, replace_string: '界'.repeat(2 * 1024 * 1024),
  }));
  await assert.rejects(regexes.api.replaceTavernRegexes(combined), /tavern_invalid_regex_options/);
  assert.equal(calls, 0);
  assert.deepEqual(regexes.api.getTavernRegexes({ type: 'global' })[0], original);
  await regexes.api.replaceTavernRegexes([{ ...original, replace_string: 'updated' }], { type: 'global' });
  await queue.flush();
  assert.equal(calls, 1);
  assert.deepEqual(errors, []);
});

test('invalid regex fields reject before poisoning the shared queue', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const calls = []; const errors = [];
  const send = async (_method, args) => {
    calls.push(args);
    const saved = args.changes[0].rules[0];
    if (!Array.isArray(saved.trimStrings) || saved.trimStrings.some(value => typeof value !== 'string') ||
        typeof saved.findRegex !== 'string' ||
        (saved.minDepth !== null && typeof saved.minDepth !== 'number') ||
        typeof saved.markdownOnly !== 'boolean') throw new Error('invalid_input: malformed regex rule');
    return { global: { revision: 'r1' } };
  };
  const queue = createTavernVariables({}, [], send, error => errors.push(error), lodash);
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], labels: { unnamedRegex: 'Unnamed' },
    regexes: { global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule()] } } },
  queue, send, plain, () => {}, lodash, () => {});
  const original = regexes.api.getTavernRegexes({ type: 'global' })[0];
  for (const invalid of [
    { trim_strings: [123] }, { find_regex: 123 }, { min_depth: 'bad' },
    { destination: { ...original.destination, display: 'yes' } },
  ]) {
    await assert.rejects(regexes.api.replaceTavernRegexes([{ ...original, ...invalid }], { type: 'global' }),
      /tavern_invalid_regex_options/);
    assert.deepEqual(regexes.api.getTavernRegexes({ type: 'global' })[0], original);
  }
  assert.equal(calls.length, 0);
  assert.equal(errors.length, 0);
  await regexes.api.replaceTavernRegexes([{ ...original, replace_string: 'updated' }], { type: 'global' });
  await queue.flush();
  assert.equal(calls.length, 1);
});

test('a duplicate macro registration cannot remove another frame\'s macro', () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} },
    { ensureReady() {} }, assert.fail, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  const text = '{{same-macro}}';
  const format = () => regexes.api.formatAsTavernRegexedString(text, 'ai_output', 'display');
  const firstFrame = new EventTarget(); const duplicateFrame = new EventTarget();
  const first = runtime.bindMacroLike(firstFrame).registerMacroLike(/\{\{same-macro\}\}/g, () => 'first');
  runtime.bindMacroLike(duplicateFrame).registerMacroLike(/\{\{same-macro\}\}/gi, () => 'duplicate');
  assert.equal(format(), 'first');
  duplicateFrame.dispatchEvent(new Event('pagehide'));
  assert.equal(format(), 'first');
  first.unregister();
  assert.equal(format(), text);
  const later = runtime.bindMacroLike(new EventTarget()).registerMacroLike(/\{\{same-macro\}\}/g, () => 'later');
  first.unregister();
  assert.equal(format(), 'later');
  later.unregister();
});

test('explicit macro unregistration only removes the calling frame registration', () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} },
    { ensureReady() {} }, assert.fail, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  const pattern = /\{\{owned\}\}/g;
  const first = runtime.bindMacroLike(new EventTarget());
  const second = runtime.bindMacroLike(new EventTarget());
  first.registerMacroLike(pattern, () => 'first');
  second.registerMacroLike(pattern, () => 'second');
  const format = () => regexes.api.formatAsTavernRegexedString('{{owned}}', 'ai_output', 'display');
  second.unregisterMacroLike(pattern);
  assert.equal(format(), 'first');
  first.unregisterMacroLike(pattern);
  assert.equal(format(), '{{owned}}');
});

test('manual macro unregistration releases its pagehide listener', () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const listeners = new Set();
  runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} },
    { ensureReady() {} }, assert.fail, plain, () => {}, lodash, () => {});
  const frame = new EventTarget();
  const add = frame.addEventListener.bind(frame);
  const remove = frame.removeEventListener.bind(frame);
  frame.addEventListener = (event, listener) => { assert.equal(event, 'pagehide'); listeners.add(listener); add(event, listener); };
  frame.removeEventListener = (event, listener) => { listeners.delete(listener); remove(event, listener); };
  const api = runtime.bindMacroLike(frame);
  for (let index = 0; index < 3; index++) {
    const registration = api.registerMacroLike(/\{\{temporary\}\}/g, () => 'value');
    assert.equal(listeners.size, 1);
    registration.unregister();
    assert.equal(listeners.size, 0);
  }
});

test('sticky custom macros format the same text on repeated reads', () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} },
    { ensureReady() {} }, assert.fail, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  const registered = runtime.bindMacroLike(new EventTarget()).registerMacroLike(/\{\{sticky\}\}/y, () => 'expanded');
  const format = () => regexes.api.formatAsTavernRegexedString('{{sticky}}', 'ai_output', 'display');
  assert.equal(format(), 'expanded');
  assert.equal(format(), 'expanded');
  registered.unregister();
});

test('a macro that unregisters itself does not skip the next macro in the current pass', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = { ensureReady() {} };
  const regexes = runtime.initializeRegexes({ epoch: 'e', messages: [], regexes: {} }, queue,
    assert.fail, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  const frame = new EventTarget();
  const api = runtime.bindMacroLike(frame);
  let first = api.registerMacroLike(/\{\{first\}\}/g, () => { first.unregister(); return 'A'; });
  const second = api.registerMacroLike(/\{\{second\}\}/g, () => 'B');
  assert.equal(regexes.api.formatAsTavernRegexedString('{{first}} {{second}}', 'ai_output', 'display'), 'A B');
  assert.equal(regexes.api.formatAsTavernRegexedString('{{first}} {{second}}', 'ai_output', 'display'), '{{first}} B');
  second.unregister();
  first = api.registerMacroLike(/\{\{promptFirst\}\}/g, () => { first.unregister(); return 'X'; });
  const promptSecond = api.registerMacroLike(/\{\{promptSecond\}\}/g, () => 'Y');
  const data = { prompt: [{ role: 'assistant', content: '{{promptFirst}} {{promptSecond}}' }] };
  await runtime.eventSource.emit('generate_after_data', data, false);
  assert.equal(data.prompt[0].content, 'X Y');
  promptSecond.unregister();
});

test('open-ended quantifier bounds count as repetition, matching + and *', () => {
  for (const shape of openRepeatedUnsafe) {
    assert.throws(() => assertWebRegexSourceSafe(shape, 'r'), /tavern_unsafe_regex: r/, shape);
  }
  for (const shape of ['(a+)+', '(a+)*', '(a*)+', '(?:A|AA)+', '(?:A|AA)*']) {
    assert.throws(() => assertWebRegexSourceSafe(shape, 'r'), /tavern_unsafe_regex: r/, shape);
  }
  // Fixed counts, finite ranges and unambiguous open repeats stay usable.
  for (const shape of ['a{2}', 'a{1,3}', 'a{1,}', '(ab){2}', '(ab){1,}', '(?:cat|dog){2}',
    '(?:cat|dog){1,3}', '(?:cat|dog){1,}', 'a{,3}', '^(?:A|AA)$']) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(shape, 'r'), shape);
  }
});

test('the regex guard accepts identity quantifiers while comparing repeated branches', () => {
  for (const findRegex of ['/^(?:a{1}|b)+$/', '/^(?:a{1,1}|b)+$/']) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(findRegex, 'r'), findRegex);
  }
  assert.equal(getRegexedString('aab', [rule({ findRegex: '/^(?:a{1}|b)+$/' })], 2,
    { isMarkdown: true }, plain), 'b');
  for (const findRegex of ['/^(?:a{1}|a)+$/', '/^(?:a{1,1}|a)+$/', '/^(?:a{0}|b)+$/']) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
  }
});

test('the regex guard checks repeated alternatives under case insensitive matching', () => {
  for (const findRegex of ['/^(?:a|AA)+$/i', '/^(?:a|AA){1,}$/i']) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('aaa', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  assert.doesNotThrow(() => assertWebRegexSourceSafe('/^(?:cat|DOG)+$/i', 'r'));
});

test('the regex guard compares decoded literal escapes in repeated alternatives', () => {
  for (const findRegex of [String.raw`/^(?:ab|a\x62)+$/`, String.raw`/^(?:ab|a\u0062)+$/`,
    String.raw`/^(?:ab|a\u{62})+$/u`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('ab', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  assert.doesNotThrow(() => assertWebRegexSourceSafe(String.raw`/^(?:ab|a\x63)+$/`, 'r'));
});

test('the regex guard decodes control escapes in repeated alternatives and atoms', () => {
  for (const findRegex of [String.raw`/^(?:\n|\x0a)+$/`, String.raw`/^(?:\0|\x00)+$/`,
    String.raw`/^(?:\cJ|\x0a)+$/`, String.raw`/^\cJ*\x0a*\cJ*\x0a*b$/`,
    String.raw`/^\t*\x09*\t*\x09*\t*\x09*b$/`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
  }
  assert.doesNotThrow(() => assertWebRegexSourceSafe(String.raw`/^(?:\n|n)+$/`, 'r'));
});

test('the regex guard compares single-character classes in repeated alternatives', () => {
  const findRegex = '/^(?:ab|a[b])+$/';
  assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/);
  assert.throws(() => getRegexedString('ab', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
    /tavern_unsafe_regex: r/);
  assert.doesNotThrow(() => assertWebRegexSourceSafe('/^(?:ab|a[c])+$/', 'r'));
});

test('the regex guard expands simple classes before comparing repeated alternatives', () => {
  const findRegex = '/^(?:a|a[ab])+$/';
  assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/);
  assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
    /tavern_unsafe_regex: r/);
  assert.throws(() => assertWebRegexSourceSafe(`/^(?:a|a[a${'b'.repeat(65)}])+$/`, 'r'),
    /tavern_unsafe_regex: r/);
  assert.doesNotThrow(() => assertWebRegexSourceSafe('/^(?:ab|a[cd])+$/', 'r'));
});

test('the regex guard compares character ranges in repeated alternatives', () => {
  const findRegex = '/^(?:a|a[a-z])+$/';
  assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/);
  assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
    /tavern_unsafe_regex: r/);
  assert.doesNotThrow(() => assertWebRegexSourceSafe('/^(?:ab|a[c-z])+$/', 'r'));
});

test('the regex guard detects wildcard overlap in repeated alternatives and adjacent atoms', () => {
  for (const findRegex of ['/^(.|a)+b$/', '/^.*a*b$/', String.raw`/^(?:.|\n)+b$/s`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of ['/^.+b$/', String.raw`/^(?:.|\n)+b$/`, String.raw`/^.*\n*b$/`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares digit shorthands with explicit classes', () => {
  for (const findRegex of [String.raw`/^(?:\d|[0-9])+b$/`, String.raw`/^\d*[0-9]*b$/`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('111!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of [String.raw`/^(?:\D|[0-9])+b$/`, String.raw`/^\D*[0-9]*b$/`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares word and whitespace shorthands with overlapping atoms', () => {
  for (const findRegex of [String.raw`/^(?:\w|[A-Za-z0-9_])+b$/`, String.raw`/^(?:\s| )+b$/`,
    String.raw`/^\w*[A-Z]*b$/`, String.raw`/^\s* *b$/`, String.raw`/^(?:\w|\u212a)+b$/iu`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of [String.raw`/^(?:\w|\W)+b$/`, String.raw`/^(?:\w|\W)+b$/iu`,
    String.raw`/^(?:\s|\S)+b$/`, String.raw`/^\W*[A-Z]*b$/`, String.raw`/^\S* *b$/`,
    String.raw`/^(?:\w|\u212a)+b$/i`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares shorthands inside character classes', () => {
  for (const findRegex of [String.raw`/^(?:[\d]|[0-9])+b$/`,
    String.raw`/^(?:[\w]|[A-Za-z0-9_])+b$/`, String.raw`/^(?:[\s]| )+b$/`,
    String.raw`/^[\w]*[A-Z]*b$/`, String.raw`/^(?:[a\d]|[0-9])+b$/`,
    String.raw`/^(?:[\w]|\u212a)+b$/iu`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of [String.raw`/^(?:[\D]|[0-9])+b$/`,
    String.raw`/^(?:[\W]|[A-Z])+b$/`, String.raw`/^(?:[\S]| )+b$/`,
    String.raw`/^(?:[\w]|\u212a)+b$/i`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares escaped literals inside character classes', () => {
  for (const findRegex of [String.raw`/^(?:a|[\x61])+b$/`,
    String.raw`/^(?:a|[\u0061])+b$/`, String.raw`/^(?:a|[\u{61}])+b$/u`,
    String.raw`/^(?:\n|[\n])+b$/`, String.raw`/^(?:\x01|[\cA])+b$/`,
    String.raw`/^(?:[a-z]|[\x61])+b$/`, String.raw`/^(?:A|[\x61])+b$/i`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('a!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of [String.raw`/^(?:a|[\x62])+b$/`, String.raw`/^(?:a|[\u{62}])+b$/u`,
    String.raw`/^(?:A|[\x61])+b$/`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares negated character classes', () => {
  for (const findRegex of ['^(?:[^a]|b)+z$', '^b*[^a]*z$',
    '^(?:[^0-9]|[A-Z])+z$', String.raw`^(?:[^\d]|a)+z$`,
    String.raw`^(?:[^\x61]|b)+z$`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('bb!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of ['^(?:[^a]|a)+z$', '^(?:[^0-9]|[0-9])+z$',
    String.raw`^(?:[^\w]|[A-Z])+z$`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares negated ASCII classes under ignoreCase', () => {
  for (const findRegex of ['/^(?:[^a]|b)+z$/i', '/^b*[^a]*z$/i',
    '/^(?:[^A-Z]|[0-9])+z$/i', String.raw`/^(?:[^\w]| )+z$/iu`,
    '/^(?:[^k]|q)+z$/iu']) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('bb!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of ['/^(?:[^a]|a)+z$/i', '/^(?:[^a]|A)+z$/i',
    '/^(?:[^A-Z]|[a-z])+z$/i',
    String.raw`/^(?:[^k]|\u212a)+z$/iu`, String.raw`/^(?:[^s]|\u017f)+z$/iu`,
    String.raw`/^(?:[^\w]|[A-Z])+z$/iu`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares escaped punctuation inside character classes', () => {
  for (const findRegex of [String.raw`/^(?:-|[\-])+z$/`, String.raw`/^(?:\]|[\]])+z$/`,
    String.raw`/^(?:\[|[\[])+z$/`, String.raw`/^(?:\.|[\.])+z$/`,
    String.raw`/^(?:b|[a\]b])+z$/`, String.raw`/^(?:[^\]]|a)+z$/`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('b!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of [String.raw`/^(?:-|[\]])+z$/`, String.raw`/^(?:\]|[\[])+z$/`,
    String.raw`/^(?:[^\]]|\])+z$/`]) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard rejects adjacent repeats of the same simple atom before execution', () => {
  for (const findRegex of ['/^a*a*a*a*a*a*a*a*a*a*$/', '/^a{1,}a+$/', '/^a*A*$/i', '/^你*你*$/',
    '/^[a]*[a]*$/', String.raw`/^\x61*\x61*$/`, '/^😀*😀*$/u',
    '/^(?:ab)*(?:ab)*$/', '/^(ab)+(ab)+$/', '/^(?:你吗)*(?:你吗)*$/',
    '/^(?:[ab])*(?:[ab])*$/', String.raw`/^(?:\d)*(?:\d)*$/`]) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/);
    assert.throws(() => getRegexedString('aaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/);
  }
  for (const safe of ['/^a*b*$/', '/^a*ba*$/', '/^a{2}a*$/', '/^[a]*[b]*$/', '/^(?:ab)*(?:cd)*$/',
    '/^(?:[ab])*(?:[cd])*$/']) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard keeps unbounded repeats through lazy quantifier suffixes', () => {
  for (const findRegex of ['/^a*?a*?b$/', '/^a+?a+?b$/', '/^a{1,}?a*?b$/']) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
    assert.throws(() => getRegexedString('aaaa!', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  for (const safe of ['/^a*?b$/', '/^a*?c*?b$/', '/^a{2}?a*?b$/']) {
    assert.doesNotThrow(() => assertWebRegexSourceSafe(safe, 'r'), safe);
  }
});

test('the regex guard compares equivalent adjacent repeated atoms', () => {
  for (const findRegex of ['/^a*[a]*a*[a]*a*[a]*a*[a]*a*[a]*b$/', '/^a*[a-z]*a*[a-z]*a*[a-z]*a*[a-z]*a*[a-z]*b$/',
    String.raw`/^\x61*[a]*b$/`, '/^A*[a]*b$/i']) {
    assert.throws(() => assertWebRegexSourceSafe(findRegex, 'r'), /tavern_unsafe_regex: r/, findRegex);
  }
  assert.doesNotThrow(() => assertWebRegexSourceSafe('/^a*[b-z]*b$/', 'r'));
});

test('the execution guard rejects open-ended shapes before any RegExp runs', () => {
  // Short inputs are deliberate: the guard throws before execution, so a hang here
  // would mean the guard did not run and no long pathological string is needed.
  for (const shape of openRepeatedUnsafe) {
    const findRegex = `/${shape}/g`;
    assert.throws(() => getRegexedString('aaa', [rule({ findRegex })], 2, { isMarkdown: true }, plain),
      /tavern_unsafe_regex: r/, findRegex);
  }
  assert.equal(getRegexedString('aaa', [rule({ findRegex: '/a{1,}/g' })], 2, { isMarkdown: true }, plain), 'b');
  assert.equal(getRegexedString('catdog', [rule({ findRegex: '/(?:cat|dog){1,}/g', replaceString: 'x' })],
    2, { isMarkdown: true }, plain), 'x');
});

test('the regex save entry point rejects unsafe repeats without mutating state', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = { ensureReady() {}, enqueue: work => work() };
  const writes = [];
  const send = async (method, args) => {
    assert.equal(method, 'replaceRegexes'); writes.push(JSON.parse(JSON.stringify(args)));
    return Object.fromEntries(args.changes.map(change => [change.scope, { revision: `r${writes.length}` }]));
  };
  const bootstrap = { epoch: 'e', messages: [], macro_environment: { char: 'Character', user: 'User' }, labels: { unnamedRegex: 'Unnamed' }, regexes: {
    global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule({ id: 'g' })] },
    preset: { owner: 'preset:p', revision: 'r0', enabled: true, rules: [rule({ id: 'p', findRegex: '/z/g', replaceString: 'y' })] },
    character: { owner: 'character:c', revision: 'r0', enabled: true, rules: [rule({ id: 'c', findRegex: '/z/g', replaceString: 'y' })] },
  } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, send, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));

  for (const shape of [...openRepeatedUnsafe, 'a*a*a*a*a*a*a*a*a*a*', '^(.|a)+b$', '^.*a*b$',
    String.raw`^(?:\d|[0-9])+b$`, String.raw`^(?:\w|[A-Za-z0-9_])+b$`, String.raw`^(?:\s| )+b$`,
    String.raw`^(?:[\w]|[A-Za-z0-9_])+b$`, String.raw`^(?:a|[\x61])+b$`,
    '^(?:[^a]|b)+z$']) {
    const current = regexes.api.getTavernRegexes({ type: 'global' })[0];
    await assert.rejects(regexes.api.replaceTavernRegexes([{ ...current, find_regex: `/${shape}/g` }], { type: 'global' }),
      /tavern_unsafe_regex: g/, shape);
    assert.equal(writes.length, 0, shape);
    assert.equal(regexes.api.getTavernRegexes({ type: 'global' })[0].find_regex, '/a/g', shape);
    assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'b', shape);
  }
  await assert.rejects(regexes.api.replaceTavernRegexes([{
    ...regexes.api.getTavernRegexes({ type: 'global' })[0], find_regex: '/^(?:[^a]|b)+z$/i',
  }], { type: 'global' }), /tavern_unsafe_regex: g/);
  await assert.rejects(regexes.api.replaceTavernRegexes([{
    ...regexes.api.getTavernRegexes({ type: 'global' })[0], find_regex: String.raw`/^(?:-|[\-])+z$/`,
  }], { type: 'global' }), /tavern_unsafe_regex: g/);
  assert.equal(writes.length, 0);
  // The same entry point still accepts, persists and applies the safe neighbouring form.
  await regexes.api.replaceTavernRegexes([{ ...regexes.api.getTavernRegexes({ type: 'global' })[0], find_regex: '/a{1,}/g' }], { type: 'global' });
  assert.equal(writes.length, 1);
  assert.equal(regexes.stores().global.rules[0].findRegex, '/a{1,}/g');
  assert.equal(regexes.api.formatAsTavernRegexedString('aaa', 'ai_output', 'display'), 'b');
});

test('the regex enable entry points refuse stored open-ended rules until they are quarantined', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const runtime = loadRuntime();
  const queue = { ensureReady() {}, enqueue: work => work() };
  const writes = [];
  const send = async (method, args) => {
    assert.equal(method, 'replaceRegexes'); writes.push(JSON.parse(JSON.stringify(args)));
    return Object.fromEntries(args.changes.map(change => [change.scope, { revision: `r${writes.length}` }]));
  };
  const bootstrap = { epoch: 'e', messages: [], macro_environment: { char: 'Character', user: 'User' }, labels: { unnamedRegex: 'Unnamed' }, regexes: {
    global: { owner: 'global', revision: 'r0', enabled: true, rules: [rule({ id: 'g' })] },
    preset: { owner: 'preset:p', revision: 'r0', enabled: true, rules: [rule({ id: 'p', findRegex: '/(a+){0,}/g', replaceString: 'y' })] },
    character: { owner: 'character:c', revision: 'r0', enabled: true, rules: [rule({ id: 'c', findRegex: '/(?:A|AA){1,}/g', replaceString: 'y' })] },
  } };
  const regexes = runtime.initializeRegexes(bootstrap, queue, send, plain, () => {}, lodash,
    target => ({ on: (event, listener) => target.addEventListener(event, listener) }));
  const display = () => regexes.api.formatAsTavernRegexedString('aaa', 'ai_output', 'display');

  // A stored open-ended rule never reaches RegExp; the scope order surfaces preset first.
  assert.throws(display, /tavern_unsafe_regex: p/);
  // Rule-level toggle: already enabled, so re-enabling is refused, disabling is the rescue.
  await assert.rejects(regexes.setRuleEnabled('preset', 'p', true, 'preset:p'), /tavern_unsafe_regex: p/);
  assert.equal(writes.length, 0);
  assert.equal(regexes.stores().preset.rules[0].disabled, false);
  await regexes.setRuleEnabled('preset', 'p', false, 'preset:p');
  assert.equal(writes.length, 1);
  assert.equal(regexes.stores().preset.rules[0].disabled, true);
  await assert.rejects(regexes.setRuleEnabled('preset', 'p', true, 'preset:p'), /tavern_unsafe_regex: p/);
  assert.equal(writes.length, 1);
  assert.equal(regexes.stores().preset.rules[0].disabled, true);
  assert.equal(regexes.stores().preset.rules[0].findRegex, '/(a+){0,}/g');
  // Quarantining the preset rule exposes the still-enabled character rule to the same guard.
  assert.throws(display, /tavern_unsafe_regex: c/);
  // Scope-level toggle: re-enabling a scope that still holds an enabled open-ended rule is refused.
  await regexes.setEnabled('character', false, 'character:c');
  assert.equal(writes.length, 2);
  assert.equal(regexes.stores().character.enabled, false);
  assert.equal(regexes.stores().character.revision, 'r2');
  await assert.rejects(regexes.setEnabled('character', true, 'character:c'), /tavern_unsafe_regex: c/);
  assert.equal(writes.length, 2);
  assert.equal(regexes.stores().character.enabled, false);
  // Both quarantines hold: the display path applies the safe rule again and nothing was rewritten.
  assert.equal(display(), 'bbb');
  assert.equal(regexes.stores().character.rules[0].findRegex, '/(?:A|AA){1,}/g');
});
