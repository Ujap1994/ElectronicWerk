/* global ewPlugin -- provided by ElectronicWerk to plugin scripts */
ewPlugin.register({
  async edit(api) {
    const { components } = await api.call('design.components', {});
    await api.call('design.set', { designator: components[0].designator, value: 'NO' });
  },
});
