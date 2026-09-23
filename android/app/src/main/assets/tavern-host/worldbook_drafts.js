// Unsaved world book editor input. It lives outside the DOM so a panel rebuild
// for an unrelated refresh cannot discard it, and outside the stored value so an
// external update cannot be written over a user's typing.
//
// A draft exists only once something was actually typed into that entry. The
// panel used to create one merely by displaying an entry, which made every shown
// entry a draft: an external update to that entry then stayed invisible while
// the save button wrote the stale first-rendered values back. An entry nobody
// edited now follows the stored value, and the stored value never overwrites an
// entry that was edited.
function createWorldbookDrafts() {
  const drafts = new Map();
  const key = (world, uid) => `${world}\u0000${uid}`;
  const fields = ['name', 'content', 'enabled'];
  const values = entry => Object.fromEntries(fields.map(field => [field, entry[field]]));
  return {
    /// Show edited fields from the draft and untouched fields from the latest
    /// stored entry, including updates that arrived after the first edit.
    view(world, entry) {
      const draft = drafts.get(key(world, entry.uid));
      if (!draft) return values(entry);
      return Object.fromEntries(fields.map(field => [field,
        draft.dirty.has(field) ? draft.values[field] : entry[field]]));
    },
    /// Records an edit and returns the version it captured. A save writes that
    /// version, so an edit made while it was in flight is not lost to it.
    edit(world, uid, changed, entry) {
      const previous = drafts.get(key(world, uid));
      const base = Object.fromEntries(fields.map(field => [field,
        !previous || !previous.dirty.has(field) || entry[field] === previous.values[field]
          ? entry[field] : previous.base[field]]));
      // The user can type the old base value after an external change. That
      // field is still edited and must retain its old base for save conflict.
      const dirty = new Set(fields.filter(field => changed[field] !== entry[field] && (
        changed[field] !== base[field] || (previous?.dirty.has(field) && entry[field] !== base[field]))));
      const draft = { values: values(changed), base, dirty };
      drafts.set(key(world, uid), draft);
      return draft;
    },
    pending(world, uid) {
      return drafts.get(key(world, uid));
    },
    /// A save clears only the draft it captured; anything typed after it stays.
    saved(world, uid, draft) {
      const latest = drafts.get(key(world, uid));
      if (latest === draft) { drafts.delete(key(world, uid)); return false; }
      if (!latest) return false;
      // The earlier save is now stored. Later typing must compare against that
      // result, including when the user changed a field back to its old value.
      for (const field of fields) {
        if (draft.dirty.has(field) && latest.base[field] === draft.base[field]) {
          latest.base[field] = draft.values[field];
          latest.dirty.delete(field);
          if (latest.values[field] !== latest.base[field]) latest.dirty.add(field);
        }
      }
      return true;
    },
    drop(world, uid) {
      drafts.delete(key(world, uid));
    },
    /// An entry the world book no longer holds cannot be edited or saved.
    keep(world, uids) {
      const prefix = `${world}\u0000`;
      for (const existing of [...drafts.keys()]) {
        if (existing.startsWith(prefix) && !uids.some(uid => existing === `${prefix}${uid}`)) drafts.delete(existing);
      }
    },
    keepWorlds(names) {
      const current = new Set(names);
      for (const existing of drafts.keys()) {
        if (!current.has(existing.slice(0, existing.indexOf('\u0000')))) drafts.delete(existing);
      }
    },
  };
}
globalThis.createWorldbookDrafts = createWorldbookDrafts;
