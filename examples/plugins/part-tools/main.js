/* global ewPlugin -- provided by ElectronicWerk to plugin scripts */
// An example plugin for ElectronicWerk (see docs/guide/plugins.md).
//
// Each command gets `api`:
//   api.call(method, params)  calls the engine (see the engine API reference)
//   api.notify(text)          shows a message in ElectronicWerk
//   api.log(text)             writes to the plugin's log
//   api.context               { doc, kind, selection, language }

/** The parts of the schematic, by designator. */
async function parts(api) {
  const reply = await api.call('design.components', {});
  return reply.components;
}

ewPlugin.register({
  // Read: how many parts, and the most common values.
  async summary(api) {
    const list = await parts(api);
    const byValue = new Map();
    for (const part of list) {
      const value = part.value || '(no value)';
      byValue.set(value, (byValue.get(value) || 0) + 1);
    }
    const common = [...byValue.entries()]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 5)
      .map(([value, count]) => `${count} × ${value}`)
      .join(', ');
    api.notify(`${list.length} parts, ${byValue.size} values. Most used: ${common}`);
  },

  // Read: parts the assembly house would ask about.
  async missing(api) {
    const list = await parts(api);
    const field = (part, name) =>
      Object.entries(part.properties || {}).find(([key]) => key.toLowerCase() === name)?.[1];
    const noFootprint = list.filter((part) => !part.footprint).map((part) => part.designator);
    const noMpn = list.filter((part) => !field(part, 'mpn')).map((part) => part.designator);
    api.notify(
      `Without footprint: ${noFootprint.join(', ') || 'none'}. ` +
        `Without part number (MPN): ${noMpn.length} of ${list.length}.`,
    );
  },

  // Edit: one undo step for all parts.
  async 'mark-dnp'(api) {
    const list = await parts(api);
    const marked = list.filter(
      (part) => /^(dnp|nc|n\/c)$/i.test((part.value || '').trim()) && !part.flags?.dnp,
    );
    if (marked.length === 0) {
      api.notify('No part has the value DNP or NC.');
      return;
    }
    await api.call('design.setMany', {
      parts: marked.map((part) => ({ designator: part.designator, flags: { dnp: true } })),
    });
    api.notify(`Marked as not placed: ${marked.map((part) => part.designator).join(', ')}`);
  },
});
