// Modified from JS-Slash-Runner 4.9.5; host dependencies replaced for Kevera, 2026-09-08.
import { _getScriptId, isBoundScriptCurrent, useScriptIframeRuntimesStore, getButtonId, getScriptsStoreByType, isPromise, klona, _ } from '../script_host';
import { ScriptButton, ScriptTree } from './scripts';
import type { PartialDeep } from 'type-fest';

type ScriptTreesOptions = {
  type: 'global' | 'preset' | 'character';
};

export function getScriptTrees(option: ScriptTreesOptions): ScriptTree[] {
  return klona(getScriptsStoreByType(option.type).script_trees);
}

export function replaceScriptTrees(script_trees: PartialDeep<ScriptTree>[], option: ScriptTreesOptions): void {
  const parsed = script_trees.map(tree => ScriptTree.parse(tree));
  const store = getScriptsStoreByType(option.type);
  store.script_trees = parsed;
}

export function updateScriptTreesWith(
  updater: (script_trees: ScriptTree[]) => PartialDeep<ScriptTree>[],
  option: ScriptTreesOptions,
  validate?: () => void,
): ScriptTree[];
export function updateScriptTreesWith(
  updater: (script_trees: ScriptTree[]) => Promise<PartialDeep<ScriptTree>[]>,
  option: ScriptTreesOptions,
  validate?: () => void,
): Promise<ScriptTree[]>;
export function updateScriptTreesWith(
  updater:
    | ((script_trees: ScriptTree[]) => PartialDeep<ScriptTree>[])
    | ((script_trees: ScriptTree[]) => Promise<PartialDeep<ScriptTree>[]>),
  option: ScriptTreesOptions,
  validate: () => void = () => {},
): ScriptTree[] | Promise<ScriptTree[]> {
  const selected = { ...option };
  const store = getScriptsStoreByType(selected.type);
  const binding = { owner: store.owner, revision: store.revision, enabled: store.enabled };
  const original = getScriptTrees(selected);
  const result = updater(klona(original));
  const commit = (trees: PartialDeep<ScriptTree>[]) => {
    validate();
    const current = getScriptsStoreByType(selected.type);
    if (current.owner !== binding.owner || current.revision !== binding.revision || current.enabled !== binding.enabled ||
      !_.isEqual(getScriptTrees(selected), original)) throw new Error('tavern_conflict: script trees changed during update');
    replaceScriptTrees(trees, selected);
    return getScriptTrees(selected);
  };
  if (isPromise(result)) {
    return result.then(commit);
  }
  return commit(result);
}

type ScriptButton = {
  name: string;
  visible: boolean;
};

export function _getButtonEvent(this: Window, button_name: string): string {
  return getButtonId(String(_getScriptId.call(this)), button_name);
}

export function _getScriptButtons(this: Window): ScriptButton[] {
  const script = useScriptIframeRuntimesStore().get(_getScriptId.call(this));
  // TODO: 对于预设脚本、角色脚本, $(window).on('pagehide') 时已经切换了角色卡, get 会失败
  if (!script || !isBoundScriptCurrent(this)) {
    return [];
  }
  return klona(script.button.buttons);
}

export function getAllEnabledScriptButtons(): { [script_id: string]: { button_id: string; button_name: string }[] } {
  return klona(useScriptIframeRuntimesStore().button_map);
}

export function _replaceScriptButtons(this: Window, script_id: string, buttons: ScriptButton[]): void;
export function _replaceScriptButtons(this: Window, buttons: ScriptButton[]): void;
export function _replaceScriptButtons(this: Window, param1: string | ScriptButton[], param2?: ScriptButton[]): void {
  const boundId = _getScriptId.call(this);
  if (!isBoundScriptCurrent(this)) return;
  const script = useScriptIframeRuntimesStore().get(typeof param1 === 'string' ? param1 : boundId);
  // TODO: 对于预设脚本、角色脚本, $(window).on('pagehide') 时已经切换了角色卡, get 会失败
  if (!script) {
    return;
  }
  const new_buttons = typeof param1 === 'string' ? param2! : param1;
  const parsed = new_buttons.map(button => ScriptButton.parse(button));
  if (!_.isEqual(script.button.buttons, parsed)) {
    script.button.buttons = parsed;
  }
}

export function _updateScriptButtonsWith(
  this: Window,
  updater: (buttons: ScriptButton[]) => ScriptButton[],
): ScriptButton[];
export function _updateScriptButtonsWith(
  this: Window,
  updater: (buttons: ScriptButton[]) => Promise<ScriptButton[]>,
): Promise<ScriptButton[]>;
export function _updateScriptButtonsWith(
  this: Window,
  updater: ((buttons: ScriptButton[]) => ScriptButton[]) | ((buttons: ScriptButton[]) => Promise<ScriptButton[]>),
): ScriptButton[] | Promise<ScriptButton[]> {
  if (!isBoundScriptCurrent(this)) throw new Error('tavern_conflict: script is no longer active');
  const original = _getScriptButtons.call(this);
  const result = updater(klona(original));
  const commit = (buttons: ScriptButton[]) => {
    if (!isBoundScriptCurrent(this) || !_.isEqual(_getScriptButtons.call(this), original)) {
      throw new Error('tavern_conflict: script buttons changed during update');
    }
    _replaceScriptButtons.call(this, buttons);
    return buttons;
  };
  if (isPromise(result)) {
    return result.then(commit);
  }
  return commit(result);
}

export function _appendInexistentScriptButtons(this: Window, script_id: string, buttons: ScriptButton[]): void;
export function _appendInexistentScriptButtons(this: Window, buttons: ScriptButton[]): void;
export function _appendInexistentScriptButtons(
  this: Window,
  param1: string | ScriptButton[],
  param2?: ScriptButton[],
): ScriptButton[] {
  const boundId = _getScriptId.call(this);
  if (!isBoundScriptCurrent(this)) return [];
  const id = typeof param1 === 'string' ? param1 : boundId;
  const script = useScriptIframeRuntimesStore().get(id);
  const new_buttons = (typeof param1 === 'string' ? param2! : param1).map(button => ScriptButton.parse(button));
  const buttons = script ? klona(script.button.buttons) : [];
  const inexistent_buttons = new_buttons.filter(button => !buttons.some(b => b.name === button.name));
  const result = [...buttons, ...inexistent_buttons];
  if (script) _replaceScriptButtons.call(this, id, result);
  return result;
}

export function _getScriptName(this: Window): string {
  // TODO: 对于预设脚本、角色脚本, $(window).on('pagehide') 时已经切换了角色卡, get 会失败
  const script = useScriptIframeRuntimesStore().get(_getScriptId.call(this));
  if (!script || !isBoundScriptCurrent(this)) {
    return '';
  }
  return script.name;
}

export function _getScriptInfo(this: Window): string {
  // TODO: 对于预设脚本、角色脚本, $(window).on('pagehide') 时已经切换了角色卡, get 会失败
  const script = useScriptIframeRuntimesStore().get(_getScriptId.call(this));
  if (!script || !isBoundScriptCurrent(this)) {
    return '';
  }
  return script.info;
}

export function _replaceScriptInfo(this: Window, info: string): void {
  const script = useScriptIframeRuntimesStore().get(_getScriptId.call(this))!;
  if (!script || !isBoundScriptCurrent(this)) {
    return;
  }
  if (typeof info !== 'string') throw new TypeError('tavern_invalid_script_info');
  script.info = info;
}
