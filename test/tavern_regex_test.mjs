import assert from 'node:assert/strict';
import { test } from 'node:test';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { createRequire } from 'node:module';
import { getRegexedString } from '../tavern/upstream/st/regex.js';
import { evaluateClassicMacros } from '../tavern/upstream/st/macros.js';
import '../android/app/src/main/assets/tavern-host/variables.js';

const rule = (value = {}) => ({ id: 'r', scriptName: 'Rule', findRegex: '/a/g', replaceString: 'b', disabled: false, placement: [2],
  markdownOnly: true, promptOnly: false, trimStrings: [], minDepth: null, maxDepth: null, substituteRegex: 0, runOnEdit: false, ...value });
const plain = text => text;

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

test('public regex APIs share versioned rules, ordered scopes and actual variable macro formatting', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const context = { window: new EventTarget(), Event, EventTarget, console, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  const runtime = context.KeveraRuntime;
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
  assert.equal(regexes.api.getTavernRegexes().length, 2); // Deprecated default excludes preset.
  const converted = regexes.api.getTavernRegexes({ type: 'global' }); converted[0].replace_string = 'e';
  const saving = regexes.api.replaceTavernRegexes(converted, { type: 'global' });
  assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'e');
  converted[0].replace_string = 'caller mutation';
  await saving;
  assert.equal(writes[0].changes[0].rules[0].replaceString, 'e');
  assert.equal(writes[0].changes[0].revision, 'r0');
  await assert.rejects(regexes.api.replaceTavernRegexes([{
    ...regexes.api.getTavernRegexes({ type: 'global' })[0],
    find_regex: '/^(?:A|AA)+$/',
  }], { type: 'global' }), /tavern_unsafe_regex: r/);
  assert.equal(writes.length, 1);
  assert.equal(regexes.api.formatAsTavernRegexedString('a', 'ai_output', 'display'), 'e');
  await regexes.setEnabled('global', false);
  assert.equal(writes[1].changes[0].revision, 'r1');
  assert.equal(refreshed, 2);
  await regexes.setEnabled('preset', false);
  await regexes.setEnabled('character', false);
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
