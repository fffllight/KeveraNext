// Selected JS-Slash-Runner entry conversion/collision code, adapted 2026-09-08.
// AFPL v9, source revision and changes in README.md.
import { _ } from '../worldbook_host';
import { parseRegexFromString } from './st/worldbook.js';
type PartialDeep<T> = any;
type WorldbookEntry = {
  uid: number;
  name: string;
  enabled: boolean;

  strategy: {
    type: 'constant' | 'selective' | 'vectorized';
    keys: (string | RegExp)[];
    keys_secondary: { logic: 'and_any' | 'and_all' | 'not_all' | 'not_any'; keys: (string | RegExp)[] };
    scan_depth: 'same_as_global' | number;
  };
  position: {
    type:
      | 'before_character_definition'
      | 'after_character_definition'
      | 'before_example_messages'
      | 'after_example_messages'
      | 'before_author_note'
      | 'after_author_note'
      | 'at_depth';
    role: 'system' | 'assistant' | 'user';
    depth: number;
    order: number;
  };

  content: string;

  probability: number;
  recursion: {
    prevent_incoming: boolean;
    prevent_outgoing: boolean;
    delay_until: null | number;
  };
  effect: {
    sticky: null | number;
    cooldown: null | number;
    delay: null | number;
  };

  extra?: Record<string, any>;
};

const _default_implicit_keys: _ImplicitKeys = {
  addMemo: true,
  matchPersonaDescription: false,
  matchCharacterDescription: false,
  matchCharacterPersonality: false,
  matchCharacterDepthPrompt: false,
  matchScenario: false,
  matchCreatorNotes: false,
  group: '',
  groupOverride: false,
  groupWeight: 100,
  caseSensitive: null,
  matchWholeWords: null,
  useGroupScoring: null,
  automationId: '',
  ignoreBudget: false,
  outletName: '',
  triggers: [],
  characterFilter: {
    isExclude: false,
    names: [],
    tags: [],
  },
} as const;
type _ImplicitKeys = {
  addMemo: true;
  matchPersonaDescription: false;
  matchCharacterDescription: false;
  matchCharacterPersonality: false;
  matchCharacterDepthPrompt: false;
  matchScenario: false;
  matchCreatorNotes: false;
  group: '';
  groupOverride: false;
  groupWeight: 100;
  caseSensitive: null;
  matchWholeWords: null;
  useGroupScoring: null;
  automationId: '';
  ignoreBudget: false,
  outletName: '',
  triggers: [],
  characterFilter: {
    isExclude: false,
    names: [],
    tags: [],
  },
};
type _OriginalWorldbookEntry = {
  uid: number;
  displayIndex: number;
  comment: string;
  disable: boolean;

  constant: boolean;
  selective: boolean;
  key: string[];
  selectiveLogic: 0 | 1 | 2 | 3; // 0: and_any, 1: not_all, 2: not_any, 3: and_all
  keysecondary: string[];
  scanDepth: number | null;
  vectorized: boolean;
  position: 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7;
  role: 0 | 1 | 2 | null; // 0: system, 1: user, 2: assistant
  depth: number;
  order: number;

  content: string;

  useProbability: boolean;
  probability: number;
  excludeRecursion: boolean;
  preventRecursion: boolean;
  delayUntilRecursion: boolean | number;
  sticky: number | null;
  cooldown: number | null;
  delay: number | null;

  extra?: Record<string, any>;
};
export function toWorldbookEntry(entry: _OriginalWorldbookEntry & _ImplicitKeys): WorldbookEntry & Partial<_ImplicitKeys> {
  let result = _({})
    .set('uid', entry.uid)
    .set('name', entry.comment)
    .set('enabled', !entry.disable)

    .set('strategy.type', entry.constant ? 'constant' : entry.vectorized ? 'vectorized' : 'selective')
    .set(
      'strategy.keys',
      entry.key.map(value => parseRegexFromString(value) ?? value),
    )
    .set('strategy.keys_secondary', {
      logic: ({ 0: 'and_any', 1: 'not_all', 2: 'not_any', 3: 'and_all' } as const)[entry.selectiveLogic],
      keys: entry.keysecondary.map(value => parseRegexFromString(value) ?? value),
    })
    .set('strategy.scan_depth', entry.scanDepth ?? 'same_as_global')

    .set(
      'position.type',
      {
        0: 'before_character_definition',
        1: 'after_character_definition',
        5: 'before_example_messages',
        6: 'after_example_messages',
        2: 'before_author_note',
        3: 'after_author_note',
        4: 'at_depth',
        7: 'outlet',
      }[entry.position],
    )
    .set('position.role', ({ 0: 'system', 1: 'user', 2: 'assistant' } as const)[entry.role ?? 0])
    .set('position.depth', entry.depth)
    .set('position.order', entry.order)

    .set('content', entry.content)

    .set('probability', entry.useProbability ? entry.probability : 100)

    .set('recursion.prevent_incoming', entry.excludeRecursion)
    .set('recursion.prevent_outgoing', entry.preventRecursion)
    .set(
      'recursion.delay_until',
      typeof entry.delayUntilRecursion === 'number' && entry.delayUntilRecursion > 0 ? entry.delayUntilRecursion : null,
    )

    .set('effect.sticky', typeof entry.sticky === 'number' && entry.sticky > 0 ? entry.sticky : null)
    .set('effect.cooldown', typeof entry.cooldown === 'number' && entry.cooldown > 0 ? entry.cooldown : null)
    .set('effect.delay', typeof entry.delay === 'number' && entry.delay > 0 ? entry.delay : null);

  if (entry.extra) {
    result = result.set('extra', entry.extra);
  }

  result = result.merge(_.pick(entry, Object.keys(_default_implicit_keys)));

  return result.value() as WorldbookEntry & _ImplicitKeys;
}
export function fromWorldbookEntry(
  entry: Pick<WorldbookEntry, 'uid'> & PartialDeep<WorldbookEntry & _ImplicitKeys>,
  display_index: number,
): _OriginalWorldbookEntry & _ImplicitKeys {
  let result = _({})
    .set('uid', entry.uid)
    .set('displayIndex', display_index)
    .set('comment', entry.name ?? '')
    .set('disable', !(entry.enabled ?? true))

    .set('constant', entry?.strategy?.type ? entry?.strategy?.type === 'constant' : true)
    .set('selective', entry?.strategy?.type === 'selective')
    .set('key', entry?.strategy?.keys?.map(_.toString) ?? [])
    .set(
      'selectiveLogic',
      (
        {
          and_any: 0,
          not_all: 1,
          not_any: 2,
          and_all: 3,
        } as const
      )[entry?.strategy?.keys_secondary?.logic ?? 'and_any'],
    )
    .set('keysecondary', entry?.strategy?.keys_secondary?.keys?.map(_.toString) ?? [])
    .set('scanDepth', entry?.strategy?.scan_depth === 'same_as_global' ? null : (entry?.strategy?.scan_depth ?? null))
    .set('vectorized', entry?.strategy?.type === 'vectorized')
    .set(
      'position',
      {
        before_character_definition: 0,
        after_character_definition: 1,
        before_example_messages: 5,
        after_example_messages: 6,
        before_author_note: 2,
        after_author_note: 3,
        at_depth: 4,
        outlet: 7,
      }[entry?.position?.type ?? 'at_depth'],
    )
    .set('role', ({ system: 0, user: 1, assistant: 2 } as const)[entry?.position?.role ?? 'system'])
    .set('depth', entry?.position?.depth ?? 4)
    .set('order', entry?.position?.order ?? 100)

    .set('content', entry.content ?? '')

    .set('useProbability', true)
    .set('probability', entry.probability ?? 100)
    .set('excludeRecursion', entry.recursion?.prevent_incoming ?? false)
    .set('preventRecursion', entry.recursion?.prevent_outgoing ?? false)
    .set('delayUntilRecursion', entry.recursion?.delay_until ?? false)
    .set('sticky', entry.effect?.sticky ?? null)
    .set('cooldown', entry.effect?.cooldown ?? null)
    .set('delay', entry.effect?.delay ?? null);

  if (entry.extra) {
    result = result.set('extra', entry.extra);
  }

  result = result.merge(_default_implicit_keys as object).merge(_.pick(entry, Object.keys(_default_implicit_keys)));

  return result.value() as _OriginalWorldbookEntry & _ImplicitKeys;
}

export function handleWorldbookEntriesCollision(
  entries: PartialDeep<WorldbookEntry>[],
): Array<Pick<WorldbookEntry, 'uid'> & PartialDeep<WorldbookEntry & _ImplicitKeys>> {
  const MAX_UID = 1_000_000 as const;

  if (entries.length > MAX_UID || entries.some(entry => entry.uid !== undefined && (!Number.isSafeInteger(entry.uid) || entry.uid < 0))) {
    throw new Error('tavern_invalid_worldbook_uid');
  }
  const requested = new Set(entries.map(entry => entry.uid).filter((uid): uid is number => uid !== undefined));
  const uid_set = new Set<number>();
  const handle_uid_collision = (index: number | undefined) => {
    if (index !== undefined && !uid_set.has(index)) {
      uid_set.add(index);
      return index;
    }
    if (index === undefined) {
      index = _.random(0, MAX_UID - 1);
    }

    let i = 1;
    while (i <= MAX_UID) {
      if (!uid_set.has(index) && !requested.has(index)) {
        uid_set.add(index);
        return index;
      }

      index = (index + i * i) % MAX_UID;
      ++i;
    }
    throw new Error('tavern_worldbook_uid_exhausted');
  };

  return entries.map(entry => ({
    ...entry,
    uid: handle_uid_collision(entry.uid),
  }));
}
