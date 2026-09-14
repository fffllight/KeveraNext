// Selected conversion from JS-Slash-Runner 8e0f4324e7d051025a333831411f03bd3145fac8.
// AFPL v9; see LICENSE. Export/types adapted for the Kevera host, 2026-09-08.
export function toLorebookEntry(entry: any): any {
  return {
    uid: entry.uid,
    display_index: entry.displayIndex,

    comment: entry.comment,
    enabled: !entry.disable,
    type: entry.constant ? 'constant' : entry.vectorized ? 'vectorized' : 'selective',
    position:
      (
        {
          0: 'before_character_definition',
          1: 'after_character_definition',
          5: 'before_example_messages',
          6: 'after_example_messages',
          2: 'before_author_note',
          3: 'after_author_note',
        } as const
      )[entry.position] ??
      (entry.role === 1 ? 'at_depth_as_user' : entry.role === 2 ? 'at_depth_as_assistant' : 'at_depth_as_system'),
    depth: entry.position === 4 ? entry.depth : null,
    order: entry.order,
    probability: entry.probability,

    key: entry.key,
    keys: entry.key,
    logic: (
      {
        0: 'and_any',
        1: 'not_all',
        2: 'not_any',
        3: 'and_all',
      } as const
    )[entry.selectiveLogic],
    filter: entry.keysecondary,
    filters: entry.keysecondary,

    scan_depth: entry.scanDepth ?? 'same_as_global',
    case_sensitive: entry.caseSensitive ?? 'same_as_global',
    match_whole_words: entry.matchWholeWords ?? 'same_as_global',
    use_group_scoring: entry.useGroupScoring ?? 'same_as_global',
    automation_id: entry.automationId || null,

    exclude_recursion: entry.excludeRecursion,
    prevent_recursion: entry.preventRecursion,
    delay_until_recursion: entry.delayUntilRecursion,

    content: entry.content,

    group: entry.group,
    group_prioritized: entry.groupOverride,
    group_weight: entry.groupWeight,
    sticky: entry.sticky || null,
    cooldown: entry.cooldown || null,
    delay: entry.delay || null,
  };
}
