// Adapted 2026-09-08 from JS-Slash-Runner 8e0f4324e7d051025a333831411f03bd3145fac8; see LICENSE.
import { _eventEmit, _eventOnce } from './event';
import { eventSource } from '../host';
import { _ } from '../script_host';
import { waitUntil } from 'async-wait-until';
import type { LiteralUnion } from 'type-fest';

let readMessageVariables: () => Record<string, any>[];
export function bindGlobalMessages(read: () => Record<string, any>[]) { readMessageVariables = read; }

function hasMvuData(variables: any): boolean {
  return _.has(variables, 'stat_data');
}

async function waitMvu() {
  try {
    await waitUntil(() => {
      const variables = readMessageVariables();
      return hasMvuData(variables[0]) || _.takeRight(variables, 10).some(hasMvuData);
    });
  } catch (error) {
    /** waitUntil 只是作为 MVU 加载的保险, 忽略超时时的报错 */
  }
}

export function initializeGlobal(global: LiteralUnion<'Mvu', string>, value: any): void {
  _.set(window, global, value);
  eventSource.emit(`global_${global}_initialized`);
}

export function _initializeGlobal(this: Window, global: LiteralUnion<'Mvu', string>, value: any): void {
  _.set(window, global, value);
  _eventEmit.call(this, `global_${global}_initialized`);
}

export async function waitGlobalInitialized(global: LiteralUnion<'Mvu', string>): Promise<void> {
  if (_.has(window, global)) {
    return;
  }
  return new Promise(resolve => {
    eventSource.once(`global_${global}_initialized`, () => {
      resolve();
    });
  });
}

export async function _waitGlobalInitialized(this: Window, global: LiteralUnion<'Mvu', string>): Promise<void> {
  if (_.has(window, global)) {
    Object.defineProperty(this, global, {
      get: () => _.get(window, global),
      configurable: true,
    });
    if (global === 'Mvu') {
      await waitMvu();
    }
    return;
  }
  return new Promise(resolve => {
    _eventOnce.call(this, `global_${global}_initialized`, async () => {
      Object.defineProperty(this, global, {
        get: () => _.get(window, global),
        configurable: true,
      });
      if (global === 'Mvu') {
        await waitMvu();
      }
      resolve();
    });
  });
}
