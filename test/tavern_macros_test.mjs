import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createRequire } from 'node:module';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { evaluateClassicMacros } from '../tavern/upstream/st/macros.js';
import '../android/app/src/main/assets/tavern-host/variables.js';

test('classic variable macros retain upstream pass order, coercions and array addition', () => {
  const values = { chat: { count: 9, array: '["first"]', blank: ' ', object: { a: 1 } }, global: {} };
  const result = evaluateClassicMacros(
    '{{getvar::count}}/{{incvar::count}}/{{setvar::count::2}}{{addvar::array::second}}' +
    '{{addvar::blank::x}}/{{getvar::array}}/{{getvar::object}}/{{getglobalvar::g}}{{setglobalvar::g::04}}',
    { char: 'A', user: 'U' }, values,
  );
  assert.equal(result.text, '3/3//["first","second"]/[object Object]/4');
  assert.deepEqual(values, { chat: { count: 3, array: '["first","second"]', blank: ' x', object: { a: 1 } }, global: { g: '04' } });
  assert.deepEqual(result.changed, ['chat', 'global']);
  assert.equal(evaluateClassicMacros('{{description}}', { char: 'A', description: '{{char}}: {{personality}}', personality: '{{user}}', user: 'U' }, values).text, 'A: U');
  assert.equal(evaluateClassicMacros('a\r\n{{trim}}\n\nb{{newline}}{{reverse:😀ab}}', {}, values).text, 'ab\nba😀');
  assert.throws(() => evaluateClassicMacros('{{setvar::x::{{char}}}}', { char: 'A' }, values), /tavern_unsupported/);
  assert.throws(() => evaluateClassicMacros('{{random::a::b}}', {}, values), /tavern_unsupported/);
  assert.throws(() => evaluateClassicMacros('{{addvar::count::Infinity}}', {}, values), /nonfinite/);
});

test('random stays rejected without a shared seed and resolves under one', () => {
  const values = { chat: {}, global: {} };
  assert.throws(() => evaluateClassicMacros('{{random::a,b}}', { char: 'A' }, values), /tavern_unsupported/);
  const seeded = environment => evaluateClassicMacros('{{random::alpha,beta,gamma}}', { char: 'A', macro_seed: environment }, values).text;
  const first = seeded('request-1');
  assert.ok(['alpha', 'beta', 'gamma'].includes(first), first);
  assert.equal(seeded('request-1'), first, 'one seed reproduces the same draw');
  // ST splits the body into arguments, so the :: form is equivalent to commas.
  const pair = evaluateClassicMacros('{{random::a::b}}', { char: 'A', macro_seed: 'request-2' }, values).text;
  assert.ok(['a', 'b'].includes(pair), pair);
  assert.equal(evaluateClassicMacros('{{random:a\u0000}}', { macro_seed: 'request-2' }, values).text, 'a\u0000');
});

test('card runtime and budget host macros read the projection and stay rejected without it', () => {
  const values = { chat: {}, global: {} };
  assert.throws(() => evaluateClassicMacros('{{creatornotes}}', { char: 'A' }, values), /tavern_unsupported/);
  assert.throws(() => evaluateClassicMacros('{{maxContext}}', { char: 'A' }, values), /tavern_unsupported/);
  const env = {
    char: 'A',
    macro_card: { depth_prompt: 'DEEP', creator_notes: 'NOTES', version: '2.1', greeting: 'HI', alternate: ['ALT'] },
    macro_budget: { max_prompt: 3840, max_context: 4096, max_response: 256 },
  };
  assert.equal(
    evaluateClassicMacros('{{chardepthprompt}}|{{creatornotes}}|{{charversion}}|{{greeting}}|{{greeting::1}}|{{greeting::5}}|{{maxPreviewFallback}}', env, values).text,
    'DEEP|NOTES|2.1|HI|ALT||{{maxPreviewFallback}}',
  );
  assert.equal(evaluateClassicMacros('{{maxPrompt}}/{{maxPromptTokens}}/{{maxContext}}/{{maxContextTokens}}/{{maxResponse}}/{{maxResponseTokens}}', env, values).text, '3840/3840/4096/4096/256/256');
  // A card whose alternates exist but whose first_mes does not still resolves the
  // indexed form instead of failing the whole request.
  const alternatesOnly = { char: 'A', macro_card: { greeting: null, alternate: ['ALT-1', 'ALT-2'] } };
  assert.equal(evaluateClassicMacros('{{greeting}}|{{greeting::1}}|{{greeting::2}}', alternatesOnly, values).text, '|ALT-1|ALT-2');
  assert.throws(() => evaluateClassicMacros('{{greeting}}', { char: 'A', macro_card: { greeting: null, alternate: [] } }, values), /tavern_unsupported/);
});

test('pick is stable per chat and random keeps ST list semantics', () => {
  const values = { chat: {}, global: {} };
  assert.throws(() => evaluateClassicMacros('{{pick::a,b}}', { char: 'A' }, values), /tavern_unsupported/);
  const chat = { char: 'A', macro_chat: 'conversation-1' };
  const first = evaluateClassicMacros('{{pick::alpha,beta,gamma}}', chat, values).text;
  assert.ok(['alpha', 'beta', 'gamma'].includes(first), first);
  assert.equal(evaluateClassicMacros('{{pick::alpha,beta,gamma}}', chat, values).text, first);
  // A different position keeps its own seed, exactly like ST's offset seed.
  const both = evaluateClassicMacros('{{pick::alpha,beta,gamma}}-{{pick::alpha,beta,gamma}}', chat, values).text;
  assert.match(both, /^[a-z]+-[a-z]+$/);
  // ST has no numeric range form, so a lone value stays literal.
  assert.equal(evaluateClassicMacros('{{random::1-5}}', { char: 'A', macro_seed: 's' }, values).text, '1-5');
  assert.equal(evaluateClassicMacros('{{pick:a\u0000}}', chat, values).text, 'a\u0000');
  assert.equal(evaluateClassicMacros('{{pick:a\\,b}}', chat, values).text, 'a,b');
});

test('host clock macros read the request stamp and stay rejected without one', () => {
  const values = { chat: {}, global: {} };
  assert.throws(() => evaluateClassicMacros('{{time}}', { char: 'A' }, values), /tavern_unsupported/);
  // The signed-offset form is the same host dependency and must not leak literally.
  assert.throws(() => evaluateClassicMacros('{{time_UTC+8}}', { char: 'A' }, values), /tavern_unsupported/);
  const stamp = { char: 'A', macro_time: '2026-09-11T15:04:05Z' };
  const format = text => evaluateClassicMacros(text, stamp, values).text;
  // UTC-offset forms are device independent, so they pin the stamp parsing.
  assert.equal(format('{{time_UTC+0}}|{{time_UTC+9}}'), '15:04|00:04');
  assert.throws(() => format('{{time_UTC+999999999999999999}}'), /tavern_invalid_time_offset/);
  assert.throws(() => format('{{time_UTC-999999999999999999}}'), /tavern_invalid_time_offset/);
  // Token formatting shares the stamp, so the local forms agree with each other.
  assert.equal(format('{{datetimeformat HH:mm}}'), format('{{isotime}}'));
  assert.equal(format('{{datetimeformat YYYY-MM-DD}}'), format('{{isodate}}'));
  assert.equal(format('{{datetimeformat [YYYY] YYYY}}'), `YYYY ${format('{{datetimeformat YYYY}}')}`);
  assert.equal(format('{{datetimeformat [HH:mm] HH:mm}}'), `HH:mm ${format('{{isotime}}')}`);
  assert.ok(['Thursday', 'Friday'].includes(format('{{weekday}}')), format('{{weekday}}'));
  assert.match(format('{{date}}'), /^\d{4}-\d{2}-\d{2}$/);
  assert.match(format('{{time}}'), /^\d{2}:\d{2}$/);
});

function host() {
  const context = { window: new EventTarget(), console, Event, EventTarget, setTimeout, clearTimeout };
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/runtime.js', import.meta.url), 'utf8'), context);
  return context.KeveraRuntime;
}

test('macro API synchronously shares helper variables and flushes captured writes before generation', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const snapshot = { macro_environment: { user: 'Reader', char: 'Character' },
    host_budget: { max_prompt: 3840, max_context: 4096, max_response: 256 }, messages: [
    { id: 'u', text: 'Input', role: 'user', swipes: ['Input'], swipe_id: 0 },
    { id: 'a', text: 'Reply', role: 'assistant', swipes: ['Reply', 'Another'], swipe_id: 0 },
  ] };
  const calls = [];
  let release; const gate = new Promise(done => { release = done; });
  const send = async (method, args) => {
    await gate; calls.push([method, JSON.parse(JSON.stringify(args))]);
    return { version: { ...args.expected, revision: `r${calls.length}` } };
  };
  const queue = globalThis.createTavernVariables(Object.fromEntries(['chat', 'global'].map(scope => [scope,
    { variables_json: '{}', version: { scope, owner: scope, revision: 'r0', epoch: 'e' } },
  ])), snapshot.messages, send, assert.fail, lodash);
  const api = host().createMacros(snapshot, queue, send).api;
  assert.equal(api.substitudeMacros('{{maxPrompt}}/{{maxContext}}/{{maxResponse}}'), '3840/4096/256');
  assert.equal(api.substitudeMacros('{{user}}→{{char}}: {{incvar::count}}/{{getvar::count}}'), 'Reader→Character: 1/1');
  assert.equal(queue.api.getVariables().count, 1);
  assert.equal(api.substitudeMacros('{{incvar::count}}/{{lastMessage}}/{{currentSwipeId}}/{{lastSwipeId}}'), '2/Reply/1/2');
  assert.equal(calls.length, 0);
  snapshot.messages[1].text = 'Edited';
  assert.equal(api.substitudeMacros('{{lastCharMessage}}/{{lastUserMessage}}/{{allChatRange}}'), 'Edited/Input/0-1');
  let flushed = false; const flush = queue.flush().then(() => { flushed = true; });
  await Promise.resolve(); assert.equal(flushed, false);
  release(); await flush;
  assert.deepEqual(calls.map(([, args]) => [args.expected.revision, JSON.parse(args.variables_json).count]), [['r0', 1], ['r1', 2]]);
  const count = calls.length;
  assert.throws(() => api.substitudeMacros('{{incvar::count}}{{random::a::b}}'), /tavern_unsupported/);
  assert.equal(api.substitudeMacros('{{unknown}}'), '{{unknown}}');
  await queue.flush(); assert.equal(calls.length, count); assert.equal(queue.api.getVariables().count, 2);
  api.substitudeMacros('{{setvar::__proto__::value}}'); await queue.flush();
  assert.equal(queue.api.getVariables().__proto__, 'value');
  assert.equal(Object.prototype.value, undefined);
});

test('macro persistence errors remain visible and poison subsequent synchronous reads', async () => {
  const lodash = createRequire(import.meta.url)('../android/app/src/main/assets/tavern-host/lodash.min.js');
  const failure = new Error('tavern_conflict'); const errors = [];
  const send = async () => { throw failure; };
  const queue = globalThis.createTavernVariables(Object.fromEntries(['chat', 'global'].map(scope => [scope,
    { variables_json: '{}', version: { scope, revision: 'r0' } },
  ])), [], send, error => errors.push(error), lodash);
  const api = host().createMacros({ macro_environment: {}, messages: [] }, queue, send).api;
  assert.equal(api.substitudeMacros('{{incvar::n}}'), '1');
  await assert.rejects(queue.flush(), error => error === failure);
  assert.deepEqual(errors, [failure]);
  assert.throws(() => api.substitudeMacros('{{getvar::n}}'), error => error === failure);
});
