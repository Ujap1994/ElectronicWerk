/* global ewPlugin, fetch -- the plugin window: ewPlugin from ElectronicWerk, fetch from the browser */
ewPlugin.register({
  async context(api) {
    const info = await api.call('engine.info', {});
    api.notify(
      `kind=${api.context.kind} selected=${api.context.selection.length} engine=${info.version}`,
    );
  },
  async rename(api) {
    const { components } = await api.call('design.components', {});
    const first = components[0];
    await api.call('design.set', { designator: first.designator, value: 'PLUGIN' });
    api.notify(`changed ${first.designator}`);
  },
  async save(api) {
    await api.call('project.save', {});
  },
  async network(api) {
    try {
      await fetch('https://example.com/');
      api.notify('network: reached');
    } catch {
      api.notify('network: blocked');
    }
  },
  async node(api) {
    api.notify(`node: ${typeof require}/${typeof process}`);
  },
  async throws() {
    throw new Error('on purpose');
  },
});
