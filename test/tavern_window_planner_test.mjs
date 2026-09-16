import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { runInNewContext } from 'node:vm';
import { test } from 'node:test';

function planner() {
  const context = {};
  runInNewContext(readFileSync(new URL('../android/app/src/main/assets/tavern-host/window_planner.js', import.meta.url), 'utf8'), context);
  return context.createMessageWindowPlanner();
}

// Panels of 100 put tops at 0, 100, 200, ...
const PANEL = 100;
const keys = count => Array.from({ length: count }, (_value, index) => `m${index}`);
// The planner runs in its own realm, so its ranges are copied into plain ones.
const range = (plan, ...args) => {
  const found = plan.window(...args);
  return found && { first: found.first, last: found.last };
};

test('the window covers the visible band and the buffer around it', () => {
  const plan = planner();
  plan.reset(keys(6), () => PANEL);
  assert.deepEqual(range(plan, 0, 100, 0), { first: 0, last: 0 });
  assert.deepEqual(range(plan, 50, 100, 0), { first: 0, last: 1 });
  assert.deepEqual(range(plan, 0, 100, 100), { first: 0, last: 1 });
  assert.deepEqual(range(plan, 200, 100, 0), { first: 2, last: 2 });
  assert.deepEqual(range(plan, 200, 100, 100), { first: 1, last: 3 });
});

test('nothing is materialized when the frontends sit outside the viewport', () => {
  const plan = planner();
  assert.equal(range(plan, 0, 100, 0), null);
  plan.reset(keys(4), () => PANEL);
  assert.equal(range(plan, 100000, 100, 240), null);
  // A helper panel above the chat pushes the whole list below the fold.
  assert.equal(range(plan, -1000, 100, 0), null);
});

test('the last index is inclusive and the first panel can start below the viewport top', () => {
  const plan = planner();
  plan.reset(keys(4), () => PANEL);
  assert.deepEqual(range(plan, 300, 100, 0), { first: 3, last: 3 });
  assert.deepEqual(range(plan, -50, 100, 0), { first: 0, last: 0 });
  assert.deepEqual(range(plan, 400, 100, 0), null);
});

test('measurements follow their message across reordering and are dropped with it', () => {
  const plan = planner();
  plan.reset(['a', 'b', 'c'], () => PANEL);
  plan.setHeight(1, 640);
  assert.equal(plan.total(), 840);
  plan.reset(['c', 'b', 'a'], () => PANEL);
  assert.equal(plan.total(), 840);
  assert.equal(plan.height(1), 640);
  plan.reset(['x', 'y'], () => PANEL);
  assert.equal(plan.total(), 200);
});

test('an estimate never overwrites a measurement and invalidation restores it', () => {
  const plan = planner();
  plan.reset(['a'], () => PANEL);
  plan.setHeight(0, 500);
  plan.setEstimate(0, 300);
  assert.equal(plan.height(0), 500);
  plan.invalidate(0);
  plan.setEstimate(0, 300);
  assert.equal(plan.height(0), 300);
  plan.setHeight(0, 700);
  plan.invalidate();
  assert.equal(plan.height(0), 700);
  assert.equal(plan.total(), 700);
});
