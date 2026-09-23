import test from 'node:test';
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import '../android/app/src/main/assets/tavern-host/variables.js';

const require = createRequire(import.meta.url);
const lodash = require('../android/app/src/main/assets/tavern-host/lodash.min.js');
const snapshot = { version: { owner: 'chat:c', revision: 'r0', epoch: 'e' }, variables_json: '{"hp":1,"items":[1,2]}' };

test('synchronous reads share ordered writes; acknowledgements advance the revision', async () => {
  const writes = [];
  const variables = globalThis.createTavernVariables({ chat: snapshot }, [], async (method, args) => {
    writes.push({ method, ...structuredClone(args) });
    return { version: { ...args.expected, revision: `r${writes.length}` } };
  }, assert.fail, lodash);
  const { api } = variables;
  const returned = api.getVariables();
  returned.hp = 99;
  assert.equal(api.getVariables().hp, 1);
  const replacement = { hp: 2, items: [1, 2] };
  assert.equal(api.replaceVariables(replacement), undefined);
  replacement.hp = 99;
  assert.equal(api.getVariables().hp, 2);
  const updated = api.insertOrAssignVariables({ hp: 3, items: [3] });
  assert.deepEqual(updated, { hp: 3, items: [3] });
  assert.equal(updated instanceof Promise, false);
  await variables.flush();
  assert.equal(writes[0].expected.revision, 'r0');
  assert.equal(writes[1].expected.revision, 'r1');
  assert.equal(JSON.parse(writes[0].variables_json).hp, 2);
  assert.deepEqual(JSON.parse(writes[1].variables_json), { hp: 3, items: [3] });
  assert.deepEqual(api.insertVariables({ hp: 10, items: [4, 5], added: true }), { hp: 3, items: [3], added: true });
  assert.deepEqual(api.deleteVariable('hp'), { variables: { items: [3], added: true }, delete_occurred: true });
  await variables.flush();
  const count = writes.length;
  assert.deepEqual(api.deleteVariable('missing.path'), { variables: { items: [3], added: true }, delete_occurred: false });
  await variables.flush();
  assert.equal(writes.length, count);
});

test('optimistic variable reads match the JSON value sent to Core', async () => {
  let submitted;
  const variables = createTavernVariables({ chat: snapshot }, [], async (_method, args) => {
    submitted = args.variables_json;
    return { version: { ...args.expected, revision: 'r1' } };
  }, assert.fail, lodash);
  variables.api.replaceVariables({ hp: NaN, optional: undefined, nested: { score: Infinity } });
  assert.deepEqual(variables.api.getVariables(), { hp: null, nested: { score: null } });
  await variables.flush();
  assert.deepEqual(JSON.parse(submitted), variables.api.getVariables());
});

test('oversized variables reject before poisoning the shared queue', async () => {
  let calls = 0;
  const errors = [];
  const variables = createTavernVariables({ chat: snapshot }, [], async (_method, args) => {
    calls++;
    if (Buffer.byteLength(args.variables_json) > 10 * 1024 * 1024) {
      throw new Error('prompt_expansion_limit');
    }
    return { version: { ...args.expected, revision: 'r1' } };
  }, error => errors.push(error), lodash);
  const original = variables.api.getVariables();
  assert.throws(() => variables.api.replaceVariables({ text: '界'.repeat(4 * 1024 * 1024) }),
    /prompt_expansion_limit/);
  assert.deepEqual(variables.api.getVariables(), original);
  assert.equal(calls, 0);
  variables.api.replaceVariables({ hp: 2 });
  await variables.flush();
  assert.equal(calls, 1);
  assert.deepEqual(errors, []);
});

test('variable updater returns the same JSON projection that subsequent reads see', async () => {
  const variables = createTavernVariables({ chat: snapshot }, [], async (_method, args) => ({
    version: { ...args.expected, revision: 'r1' },
  }), assert.fail, lodash);
  const sync = variables.api.updateVariablesWith(() => ({ score: NaN, optional: undefined }));
  assert.deepEqual(sync, { score: null });
  assert.deepEqual(sync, variables.api.getVariables());
  const asyncResult = await variables.api.updateVariablesWith(async () => ({ nested: { score: Infinity } }));
  assert.deepEqual(asyncResult, { nested: { score: null } });
  assert.deepEqual(asyncResult, variables.api.getVariables());
  await variables.flush();
});

test('an async variable updater cannot overwrite a write made while it waited', async () => {
  const writes = [];
  const variables = createTavernVariables({ chat: snapshot }, [], async (_method, args) => {
    writes.push(JSON.parse(args.variables_json));
    return { version: { ...args.expected, revision: `r${writes.length}` } };
  }, assert.fail, lodash);
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  const pending = variables.api.updateVariablesWith(async value => {
    await gate; value.hp = 2; return value;
  });
  variables.api.replaceVariables({ hp: 10 });
  release();
  await assert.rejects(pending, /tavern_conflict/);
  assert.deepEqual(variables.api.getVariables(), { hp: 10 });
  await variables.flush();
  assert.deepEqual(writes, [{ hp: 10 }]);
  assert.throws(() => variables.api.updateVariablesWith(value => {
    variables.api.replaceVariables({ hp: 20 });
    return value;
  }), /tavern_conflict/);
  assert.deepEqual(variables.api.getVariables(), { hp: 20 });
  await variables.flush();
  assert.deepEqual(writes, [{ hp: 10 }, { hp: 20 }]);
});

test('an async variable updater keeps its original scope when caller options change', async () => {
  const target = scope => ({ version: { owner: scope, scope: { type: scope }, revision: 'r0', epoch: 'e' }, variables_json: '{}' });
  const writes = [];
  const variables = createTavernVariables({ chat: target('chat'), global: target('global') }, [],
    async (_method, args) => {
      writes.push({ scope: args.expected.scope.type, value: JSON.parse(args.variables_json) });
      return { version: { ...args.expected, revision: 'r1' } };
    }, assert.fail, lodash);
  let release; const gate = new Promise(resolve => { release = resolve; });
  const option = { type: 'chat' };
  const pending = variables.api.updateVariablesWith(async value => {
    await gate; value.count = 1; return value;
  }, option);
  option.type = 'global';
  release();
  assert.deepEqual(await pending, { count: 1 });
  await variables.flush();
  assert.deepEqual(writes, [{ scope: 'chat', value: { count: 1 } }]);
  assert.deepEqual(variables.api.getVariables({ type: 'global' }), {});
});

test('an async variable updater cannot write into a new owner with identical values', async () => {
  const writes = [];
  const variables = createTavernVariables({ chat: snapshot }, [], async (_method, args) => {
    writes.push(structuredClone(args));
    return { version: { ...args.expected, revision: 'r1' } };
  }, assert.fail, lodash);
  let release; const gate = new Promise(resolve => { release = resolve; });
  const pending = variables.api.updateVariablesWith(async value => {
    await gate;
    value.hp = 2;
    return value;
  });
  variables.replaceSnapshots({ chat: {
    version: { ...snapshot.version, owner: 'chat:other' }, variables_json: snapshot.variables_json,
  } });
  release();
  await assert.rejects(pending, /tavern_conflict/);
  await variables.flush();
  assert.equal(writes.length, 0);
  assert.deepEqual(variables.api.getVariables(), JSON.parse(snapshot.variables_json));
});

test('mutable message variables match their captured saveChat JSON', () => {
  const message = { id: 'm', swipe_ids: ['m'] };
  const variables = createTavernVariables({ 'message:m': {
    version: { owner: 'message:m', revision: 'r0', epoch: 'e' }, variables_json: '{}',
  } }, [message], assert.fail, assert.fail, lodash);
  variables.replaceMutableMessageVariables('m', { hp: NaN, optional: undefined });
  assert.deepEqual(variables.mutableMessageVariables('m'), { hp: null });
  variables.mutableMessageVariables('m').score = Infinity;
  const [write] = variables.prepareMutableMessageWrites();
  write.apply();
  assert.deepEqual(variables.mutableMessageVariables('m'), JSON.parse(write.command().variables_json));
});

test('merged variables follow upstream shallow precedence and iframe scope', () => {
  const values = {
    global: { key: 'global', nested: { global: 1 }, globalOnly: 1 },
    preset: { presetOnly: 1 },
    character: { key: 'character', characterOnly: 1 },
    chat: { key: 'chat', nested: { chat: 1 } },
    'message:m0': { key: 'first', nested: { message: 1 } },
    'message:m1': { key: 'second' },
    'message:m2': { future: 1 },
  };
  const snapshots = Object.fromEntries(Object.entries(values).map(([key, value]) => [key, {
    version: { ...snapshot.version, owner: key }, variables_json: JSON.stringify(value),
  }]));
  const variables = globalThis.createTavernVariables(snapshots, ['m0', 'm1', 'm2'].map(id => ({ id })), assert.fail, assert.fail, lodash);
  variables.attachScripts({ getScriptData: id => { assert.equal(id, 's'); return { key: 'script', scriptOnly: 1 }; } });
  const message = variables.bindFrame(undefined, 1);
  const merged = message.getAllVariables();
  assert.deepEqual(merged, { key: 'second', nested: { message: 1 }, globalOnly: 1, characterOnly: 1 });
  merged.nested.message = 99;
  assert.equal(message.getAllVariables().nested.message, 1);
  const script = variables.bindFrame('s');
  assert.deepEqual(script.getAllVariables(), { key: 'chat', nested: { chat: 1 }, globalOnly: 1, characterOnly: 1, scriptOnly: 1 });
  assert.deepEqual(script.getVariables({ type: 'script', script_id: 'another' }), { key: 'script', scriptOnly: 1 });
});

test('failed persistence poisons dependent work and is observable through flush', async () => {
  const failure = new Error('tavern_conflict');
  const errors = [];
  let calls = 0;
  const variables = globalThis.createTavernVariables({ chat: snapshot }, [], async () => {
    calls++;
    throw failure;
  }, error => errors.push(error), lodash);
  variables.api.replaceVariables({ hp: 2 });
  variables.api.replaceVariables({ hp: 3 });
  await assert.rejects(variables.flush(), { message: 'tavern_conflict' });
  assert.equal(calls, 1);
  assert.deepEqual(errors, [failure]);
  assert.throws(() => variables.api.getVariables(), { message: 'tavern_conflict' });
});
