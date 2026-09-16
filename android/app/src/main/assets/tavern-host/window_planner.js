// Pure geometry for the message frontends. The host owns the DOM and the
// iframes; this only decides which message indices stay materialized for a
// scroll position.
//
// Heights are occupied panel heights: the render height of a message plus the
// header, padding and margin the host draws around it.
globalThis.createMessageWindowPlanner = function createMessageWindowPlanner() {
  let keys = [];
  let entries = []; // { height, measured }
  let offsets = null; // cumulative tops, null while stale

  function ensureOffsets() {
    if (offsets) return;
    offsets = new Array(entries.length + 1);
    let total = 0;
    for (let index = 0; index < entries.length; index++) {
      offsets[index] = total;
      total += entries[index].height;
    }
    offsets[entries.length] = total;
  }

  return {
    reset: function (nextKeys, estimateFor) {
      const previous = new Map();
      for (let index = 0; index < keys.length; index++) previous.set(keys[index], entries[index]);
      keys = Array.from(nextKeys);
      // A measurement only describes the message it came from, so it survives
      // reordering and is dropped for anything new.
      entries = keys.map((key, index) => {
        const kept = previous.get(key);
        return kept && kept.measured ? kept : { height: estimateFor(index), measured: false };
      });
      offsets = null;
    },
    invalidate: function (index) {
      if (index === undefined) {
        for (const entry of entries) entry.measured = false;
        return;
      }
      if (entries[index]) entries[index].measured = false;
    },
    setHeight: function (index, height) {
      const entry = entries[index];
      if (!entry) return;
      // Rounding keeps placeholder heights and these sums identical.
      const value = Math.max(0, Math.round(height));
      if (entry.measured && entry.height === value) return;
      entry.height = value;
      entry.measured = true;
      offsets = null;
    },
    setEstimate: function (index, height) {
      const entry = entries[index];
      if (!entry || entry.measured) return;
      const value = Math.max(0, Math.round(height));
      if (entry.height === value) return;
      entry.height = value;
      offsets = null;
    },
    height: index => (entries[index] ? entries[index].height : 0),
    total: function () {
      ensureOffsets();
      return offsets[entries.length];
    },
    // The first and last index whose panel intersects the visible band widened
    // by `buffer`, or null when the whole list sits outside it. `scrollTop` is
    // measured from the first panel's top.
    window: function (scrollTop, viewport, buffer) {
      ensureOffsets();
      const from = scrollTop - buffer;
      const to = scrollTop + viewport + buffer;
      let first = -1;
      let last = -1;
      for (let index = 0; index < entries.length; index++) {
        const top = offsets[index];
        if (top + entries[index].height <= from) continue;
        if (top >= to) break;
        if (first < 0) first = index;
        last = index;
      }
      return first < 0 ? null : { first, last };
    },
  };
};
