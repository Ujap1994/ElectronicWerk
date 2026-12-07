/**
 * Power distribution: the DC voltage drop of a supply net. Choose the net,
 * the pad the current comes from with its voltage and what the parts draw;
 * the analysis shows the voltage at every load, tracks and vias that carry
 * more than IPC-2152 allows, and a picture of the drop on every layer. The
 * setting is kept with the board.
 */
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { Modal } from '../components/Modal';
import { NumberInput, SelectInput } from '../libedit/fields';
import { useProject } from '../project/ProjectProvider';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';

interface PadInfo {
  readonly designator: string;
  readonly pad: string;
  readonly value: string;
  readonly footprint: string;
  readonly throughHole: boolean;
}

interface PadRef {
  readonly designator: string;
  readonly pad: string;
}

interface Load extends PadRef {
  readonly current: number;
}

interface Setting {
  readonly net: string;
  readonly source: PadRef;
  readonly voltage: number;
  readonly loads: readonly Load[];
}

interface PadsReply {
  readonly pads: readonly PadInfo[];
  readonly suggested: { readonly source: PadRef | null; readonly voltage: number | null };
  readonly saved: Setting | null;
}

interface Result {
  readonly voltage: number;
  readonly loads: readonly (Load & { voltage: number | null; drop: number | null })[];
  readonly current: number;
  readonly maxDrop: number;
  readonly maxDropPercent: number;
  readonly loss: number;
  readonly tracks: readonly {
    readonly id: string;
    readonly current: number;
    readonly limit: number;
    readonly width: number;
    readonly at: [number, number];
  }[];
  readonly vias: readonly {
    readonly id: string;
    readonly pad?: PadRef;
    readonly current: number;
    readonly limit: number;
    readonly at: [number, number];
  }[];
  readonly spots: readonly {
    readonly layer: string;
    readonly at: [number, number];
    readonly density: number;
    readonly limit: number;
  }[];
  readonly missing: readonly PadRef[];
  readonly layers: readonly {
    readonly layer: string;
    readonly name: string;
    /** The drops the colours of the picture run between. */
    readonly min: number;
    readonly max: number;
    readonly svg: string;
  }[];
  readonly colors: readonly string[];
  readonly converged: boolean;
}

/** One finding to look at on the board. */
interface Warning {
  readonly text: string;
  /** The text for the same finding on several tracks or vias. */
  readonly many?: (count: number) => string;
  readonly id: string | null;
  readonly at: [number, number] | null;
}

/** Supply nets first: names with a voltage, VCC, VDD, GND … */
const SUPPLY = /^[+-]?\d|^\+|\d+V\d*|V(CC|DD|IN|BAT|BUS|SS|EE)|GND|PWR|SUPPLY/iu;

const key = (p: PadRef): string => `${p.designator}.${p.pad}`;

export function PowerDialog({
  doc,
  onShow,
  onClose,
}: {
  readonly doc: string;
  /** Shows an item on the board (the dialog closes). */
  readonly onShow: (id: string | null, at: [number, number]) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine, snapshot } = useAppState();
  const { notify } = useProject();
  const [nets, setNets] = useState<readonly string[] | null>(null);
  const [net, setNet] = useState('');
  const [pads, setPads] = useState<PadsReply | null>(null);
  const [source, setSource] = useState('');
  const [voltage, setVoltage] = useState(0);
  // Currents in milliamperes by pad.
  const [currents, setCurrents] = useState<Readonly<Record<string, number>>>({});
  const [filter, setFilter] = useState('');
  const [temperature, setTemperature] = useState(25);
  const [plating, setPlating] = useState(25);
  const [rise, setRise] = useState(10);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<Result | null>(null);
  const [layer, setLayer] = useState(0);

  const number = (value: number, digits: number): string =>
    new Intl.NumberFormat(snapshot.language, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(value);
  const amperes = (value: number): string =>
    Math.abs(value) < 1
      ? `${number(value * 1000, 0)} mA`
      : `${number(value, Math.abs(value) < 10 ? 2 : 1)} A`;
  const millivolts = (value: number): string =>
    `${number(value * 1000, Math.abs(value) < 0.01 ? 2 : 1)} mV`;

  // The nets of the board, supply nets first.
  useEffect(() => {
    let cancelled = false;
    engine
      .call<{ nets: readonly { name: string; pads: number }[] }>('pcb.nets', { doc })
      .then((reply) => {
        if (cancelled) {
          return;
        }
        const names = reply.nets
          .filter((n) => n.pads > 1)
          .map((n) => n.name)
          .sort((a, b) => {
            const supply = Number(SUPPLY.test(b)) - Number(SUPPLY.test(a));
            return supply === 0 ? a.localeCompare(b, undefined, { numeric: true }) : supply;
          });
        setNets(names);
        // A positive supply first (the drop of ground is shown as a rise).
        setNet(names.find((n) => SUPPLY.test(n) && !/GND|VSS/iu.test(n)) ?? names[0] ?? '');
      })
      .catch((error: unknown) => {
        notify(errorMessage(t, error), 'error');
      });
    return () => {
      cancelled = true;
    };
  }, [engine, doc, notify, t]);

  // The pads of the net, with the saved setting or suggestions.
  useEffect(() => {
    if (net === '') {
      return undefined;
    }
    let cancelled = false;
    engine
      .call<PadsReply>('pcb.powerPads', { doc, net })
      .then((reply) => {
        if (cancelled) {
          return;
        }
        setPads(reply);
        const saved = reply.saved;
        const first = reply.suggested.source ?? reply.pads[0] ?? null;
        setSource(saved !== null ? key(saved.source) : first === null ? '' : key(first));
        setVoltage(saved?.voltage ?? reply.suggested.voltage ?? 0);
        const next: Record<string, number> = {};
        for (const load of saved?.loads ?? []) {
          next[key(load)] = Math.round(load.current * 1e6) / 1e3;
        }
        setCurrents(next);
      })
      .catch((error: unknown) => {
        notify(errorMessage(t, error), 'error');
      });
    return () => {
      cancelled = true;
    };
  }, [engine, doc, net, notify, t]);

  const sourcePad = pads?.pads.find((p) => key(p) === source) ?? null;
  const shown = useMemo(() => {
    const words = filter
      .toLowerCase()
      .split(/\s+/u)
      .filter((w) => w !== '');
    return (pads?.pads ?? []).filter(
      (p) =>
        key(p) !== source && words.every((w) => `${key(p)} ${p.value}`.toLowerCase().includes(w)),
    );
  }, [pads, source, filter]);

  const setting = (): Setting | null => {
    if (sourcePad === null) {
      return null;
    }
    const loads: Load[] = (pads?.pads ?? [])
      .filter((p) => key(p) !== source && (currents[key(p)] ?? 0) > 0)
      .map((p) => ({
        designator: p.designator,
        pad: p.pad,
        current: (currents[key(p)] ?? 0) / 1000,
      }));
    return {
      net,
      source: { designator: sourcePad.designator, pad: sourcePad.pad },
      voltage,
      loads,
    };
  };

  // Keeps the setting with the board when it changed (one undo step).
  const save = async (next: Setting): Promise<void> => {
    if (JSON.stringify(pads?.saved ?? null) === JSON.stringify(next)) {
      return;
    }
    const props = await engine.call<{ power?: Setting[] }>('document.properties', { doc });
    const power = [...(props.power ?? []).filter((p) => p.net !== next.net), next];
    await engine.call('document.setProperties', { doc, props: { power } });
    setPads((current) => (current === null ? current : { ...current, saved: next }));
  };

  const run = (): void => {
    const next = setting();
    if (next === null) {
      return;
    }
    setBusy(true);
    engine
      .call<Result>(
        'pcb.powerAnalysis',
        {
          doc,
          ...next,
          temperature,
          plating: plating * 1000,
          rise,
        },
        300_000,
      )
      .then(async (reply) => {
        setResult(reply);
        setLayer((current) => (current < reply.layers.length ? current : 0));
        await save(next);
      })
      .catch((error: unknown) => {
        notify(errorMessage(t, error), 'error');
      })
      .finally(() => {
        setBusy(false);
      });
  };

  const warnings: Warning[] = [];
  if (result !== null) {
    for (const load of result.loads) {
      if (load.drop === null) {
        warnings.push({
          text: t('board.power.notConnected', { pad: key(load) }),
          id: null,
          at: null,
        });
      }
    }
    for (const pad of result.missing) {
      warnings.push({ text: t('board.power.missing', { pad: key(pad) }), id: null, at: null });
    }
    for (const track of result.tracks.filter((tr) => tr.current > tr.limit)) {
      const values = {
        current: amperes(track.current),
        limit: amperes(track.limit),
        width: number(track.width / 1e6, 2),
      };
      warnings.push({
        text: t('board.power.trackOver', values),
        many: (count) => t('board.power.tracksOver', { ...values, count }),
        id: track.id,
        at: track.at,
      });
    }
    for (const via of result.vias.filter((v) => v.current > v.limit)) {
      warnings.push({
        text:
          via.pad === undefined
            ? t('board.power.viaOver', {
                current: amperes(via.current),
                limit: amperes(via.limit),
              })
            : t('board.power.padOver', {
                pad: key(via.pad),
                current: amperes(via.current),
                limit: amperes(via.limit),
              }),
        ...(via.pad === undefined
          ? {
              many: (count: number) =>
                t('board.power.viasOver', {
                  count,
                  current: amperes(via.current),
                  limit: amperes(via.limit),
                }),
            }
          : {}),
        id: via.pad === undefined ? via.id : null,
        at: via.at,
      });
    }
    for (const spot of result.spots.filter((s) => s.density > s.limit)) {
      warnings.push({
        text: t('board.power.zoneOver', {
          density: number(spot.density, 2),
          limit: number(spot.limit, 2),
        }),
        id: null,
        at: spot.at,
      });
    }
  }
  // The same finding on several tracks once, with how often.
  const grouped: (Warning & { count: number })[] = [];
  for (const warning of warnings) {
    const known = grouped.find((g) => g.text === warning.text);
    if (known === undefined) {
      grouped.push({ ...warning, count: 1 });
    } else {
      known.count += 1;
    }
  }
  const worst = result?.loads.reduce<(typeof result.loads)[number] | null>(
    (best, load) =>
      load.drop !== null && (best === null || (best.drop ?? 0) < load.drop) ? load : best,
    null,
  );
  const picture = result?.layers[layer];

  return (
    <Modal
      title={t('board.power.title')}
      onClose={onClose}
      testId="power-dialog"
      className="dialog--full"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('board.power.close')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={busy || sourcePad === null}
            data-testid="power-run"
            onClick={run}
          >
            {busy ? t('board.power.running') : t('board.power.run')}
          </button>
        </>
      }
    >
      <p className="field__hint">{t('board.power.hint')}</p>
      {nets === null ? (
        <p className="dialog__text dialog__text--muted">{t('board.rules.loading')}</p>
      ) : nets.length === 0 ? (
        <p className="field__hint">{t('board.power.noNets')}</p>
      ) : (
        <div className="power">
          <section className="power__setup">
            <div className="board-form board-form--grid">
              <SelectInput
                label={t('board.power.net')}
                value={net}
                testId="power-net"
                options={nets.map((n) => [n, n] as const)}
                onSave={(value) => {
                  setResult(null);
                  setNet(value);
                }}
              />
              <SelectInput
                label={t('board.power.source')}
                value={source}
                testId="power-source"
                options={(pads?.pads ?? []).map(
                  (p) => [key(p), p.value === '' ? key(p) : `${key(p)} (${p.value})`] as const,
                )}
                onSave={setSource}
              />
              <NumberInput
                label={t('board.power.voltage')}
                value={voltage}
                suffix="V"
                testId="power-voltage"
                onSave={setVoltage}
              />
            </div>
            <div className="power__loads-head">
              <h3 className="power__heading">{t('board.power.loads')}</h3>
              {(pads?.pads.length ?? 0) > 12 && (
                <input
                  type="search"
                  className="field__control power__filter"
                  placeholder={t('board.power.filter')}
                  aria-label={t('board.power.filter')}
                  value={filter}
                  data-testid="power-filter"
                  onChange={(event) => {
                    setFilter(event.target.value);
                  }}
                />
              )}
            </div>
            <p className="field__hint">{t('board.power.loadsHint')}</p>
            <div className="power__table-wrap">
              <table className="table power__table" data-testid="power-loads">
                <thead>
                  <tr>
                    <th>{t('board.power.pad')}</th>
                    <th>{t('board.power.part')}</th>
                    <th className="power__number">{t('board.power.current')}</th>
                  </tr>
                </thead>
                <tbody>
                  {shown.map((p) => (
                    <tr key={key(p)}>
                      <td>{key(p)}</td>
                      <td className="power__muted">{p.value}</td>
                      <td className="power__number">
                        <NumberInput
                          bare
                          label=""
                          ariaLabel={t('board.power.currentOf', { pad: key(p) })}
                          value={currents[key(p)] ?? 0}
                          min={0}
                          suffix="mA"
                          testId={`power-load-${p.designator}-${p.pad}`}
                          onSave={(value) => {
                            setCurrents((current) => ({ ...current, [key(p)]: value }));
                          }}
                        />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
            <details className="power__options" data-testid="power-options">
              <summary>{t('board.power.options')}</summary>
              <div className="board-form board-form--grid">
                <NumberInput
                  label={t('board.power.temperature')}
                  value={temperature}
                  suffix="°C"
                  testId="power-temperature"
                  onSave={setTemperature}
                />
                <NumberInput
                  label={t('board.power.plating')}
                  value={plating}
                  min={1}
                  suffix="µm"
                  testId="power-plating"
                  onSave={setPlating}
                />
                <NumberInput
                  label={t('board.power.rise')}
                  value={rise}
                  min={1}
                  suffix="K"
                  testId="power-rise"
                  onSave={setRise}
                />
              </div>
            </details>
          </section>
          <section className="power__result" data-testid="power-results">
            {result === null ? (
              <p className="field__hint">{t('board.power.noResult')}</p>
            ) : (
              <>
                <p className="power__summary" data-testid="power-summary">
                  {worst === null || worst === undefined
                    ? t('board.power.noLoads')
                    : result.voltage === 0
                      ? t('board.power.summaryGround', {
                          drop: millivolts(result.maxDrop),
                          pad: key(worst),
                          current: amperes(result.current),
                          loss: `${number(result.loss * 1000, 1)} mW`,
                        })
                      : t('board.power.summary', {
                          drop: millivolts(result.maxDrop),
                          percent: number(result.maxDropPercent, 2),
                          pad: key(worst),
                          current: amperes(result.current),
                          loss: `${number(result.loss * 1000, 1)} mW`,
                        })}
                </p>
                {result.loads.length > 0 && (
                  <table className="table power__table" data-testid="power-load-results">
                    <thead>
                      <tr>
                        <th>{t('board.power.pad')}</th>
                        <th className="power__number">{t('board.power.current')}</th>
                        {result.voltage !== 0 && (
                          <th className="power__number">{t('board.power.voltageAt')}</th>
                        )}
                        <th className="power__number">
                          {result.voltage === 0
                            ? t('board.power.riseColumn')
                            : t('board.power.drop')}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {result.loads.map((load) => (
                        <tr
                          key={key(load)}
                          data-testid={`power-result-${load.designator}-${load.pad}`}
                        >
                          <td>{key(load)}</td>
                          <td className="power__number">{amperes(load.current)}</td>
                          {result.voltage !== 0 && (
                            <td className="power__number">
                              {load.voltage === null ? '–' : `${number(load.voltage, 3)} V`}
                            </td>
                          )}
                          <td className="power__number">
                            {load.drop === null ? '–' : millivolts(load.drop)}
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
                {grouped.length === 0 ? (
                  <p className="power__ok" data-testid="power-ok">
                    {t('board.power.allWithin', { rise: number(rise, 0) })}
                  </p>
                ) : (
                  <ul className="power__warnings" data-testid="power-warnings">
                    {grouped.map((warning, index) => (
                      <li key={warning.text}>
                        <span>
                          {warning.count > 1 && warning.many !== undefined
                            ? warning.many(warning.count)
                            : warning.text}
                        </span>
                        {warning.at !== null && (
                          <button
                            type="button"
                            className="button button--small"
                            data-testid={`power-show-${String(index)}`}
                            onClick={() => {
                              if (warning.at !== null) {
                                onShow(warning.id, warning.at);
                              }
                            }}
                          >
                            {t('board.power.show')}
                          </button>
                        )}
                      </li>
                    ))}
                  </ul>
                )}
                {result.layers.length > 0 && (
                  <>
                    <div className="segmented" role="tablist">
                      {result.layers.map((l, index) => (
                        <button
                          key={l.layer}
                          type="button"
                          role="tab"
                          aria-selected={index === layer}
                          className={
                            index === layer
                              ? 'segmented__item segmented__item--active'
                              : 'segmented__item'
                          }
                          data-testid={`power-layer-${l.layer}`}
                          onClick={() => {
                            setLayer(index);
                          }}
                        >
                          {l.name}
                        </button>
                      ))}
                    </div>
                    {picture !== undefined && (
                      <img
                        className="power__picture"
                        alt={t('board.power.pictureOf', { layer: picture.name })}
                        src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(picture.svg)}`}
                        data-testid="power-picture"
                      />
                    )}
                    <div className="power__legend" aria-hidden="true">
                      <span>{millivolts(picture?.min ?? 0)}</span>
                      <span
                        className="power__scale"
                        style={{
                          background: `linear-gradient(to right, ${result.colors.join(', ')})`,
                        }}
                      />
                      <span>{millivolts(picture?.max ?? 0)}</span>
                    </div>
                  </>
                )}
                {!result.converged && (
                  <p className="field__hint">{t('board.power.notConverged')}</p>
                )}
              </>
            )}
          </section>
        </div>
      )}
    </Modal>
  );
}
