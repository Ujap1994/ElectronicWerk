/**
 * Fan-out: a short track and a via at every pad of the selected parts
 * (BGA grids get dog-bones out of every quarter, QFN and other rows lead
 * outwards; vias in the pads where nothing else fits). The summary says
 * what every part gets and which pads are left out, and why.
 */
import { useEffect, useState, type ReactNode } from 'react';

import type { MessageKey } from '@shared/i18n';
import type { Units } from '@shared/project';

import { Modal } from '../components/Modal';
import { CheckInput, LengthInput } from '../libedit/fields';
import { useProject } from '../project/ProjectProvider';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';

type Style = 'auto' | 'dogBone' | 'viaInPad';
type ViaKind = 'through' | 'micro';

const STYLES: readonly Style[] = ['auto', 'dogBone', 'viaInPad'];
const REASONS = ['connected', 'noRoom', 'noNet', 'unused', 'throughHole'] as const;

interface FanoutPart {
  readonly designator: string;
  readonly package: 'grid' | 'perimeter';
  readonly dogBones: number;
  readonly inPad: number;
  readonly thermal: number;
}

interface FanoutReply {
  readonly parts: readonly FanoutPart[];
  readonly reasons: Readonly<Partial<Record<(typeof REASONS)[number], number>>>;
  readonly vias: number;
  readonly tracks: number;
  readonly select?: readonly string[];
}

/** Own via and track sizes (advanced mode), or the design rules'. */
interface Sizes {
  readonly diameter: number;
  readonly drill: number;
  readonly width: number;
}

export function FanoutDialog({
  doc,
  units,
  footprints,
  onApplied,
  onClose,
}: {
  readonly doc: string;
  readonly units: Units;
  /** The selected footprints. */
  readonly footprints: readonly string[];
  readonly onApplied: (select: readonly string[]) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine, snapshot } = useAppState();
  const { notify } = useProject();
  const advanced = snapshot.settings.workMode === 'advanced';
  const [style, setStyle] = useState<Style>('auto');
  const [via, setVia] = useState<ViaKind>('through');
  const [thermal, setThermal] = useState(true);
  const [sizes, setSizes] = useState<Sizes | null>(null);
  const [preview, setPreview] = useState<FanoutReply | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const params = {
    doc,
    footprints,
    style,
    via,
    thermal,
    ...(advanced && sizes !== null ? sizes : {}),
  };
  const key = JSON.stringify(params);

  useEffect(() => {
    if (footprints.length === 0) {
      return undefined;
    }
    let cancelled = false;
    engine
      .call<FanoutReply>('pcb.fanout', JSON.parse(key) as unknown)
      .then((reply) => {
        if (!cancelled) {
          setPreview(reply);
          setProblem(null);
        }
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          setPreview(null);
          setProblem(errorMessage(t, error));
        }
      });
    return () => {
      cancelled = true;
    };
  }, [engine, key, footprints.length, t]);

  const apply = (): void => {
    setBusy(true);
    engine
      .call<FanoutReply>('pcb.fanout', { ...params, apply: true })
      .then((reply) => {
        notify(t('board.fanout.done', { count: reply.vias }));
        onApplied(reply.select ?? []);
        onClose();
      })
      .catch((error: unknown) => {
        notify(errorMessage(t, error), 'error');
      })
      .finally(() => {
        setBusy(false);
      });
  };

  const skipped = REASONS.filter((reason) => (preview?.reasons[reason] ?? 0) > 0);
  return (
    <Modal
      title={t('board.fanout.title')}
      onClose={onClose}
      testId="fanout-dialog"
      className="dialog--wide"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('board.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={busy || preview === null || preview.vias === 0}
            data-testid="fanout-apply"
            onClick={apply}
          >
            {t('board.fanout.apply')}
          </button>
        </>
      }
    >
      <p className="field__hint">{t('board.fanout.hint')}</p>
      {footprints.length === 0 ? (
        <p className="field__hint" data-testid="fanout-none">
          {t('board.fanout.none')}
        </p>
      ) : (
        <>
          <div className="board-form board-form--grid">
            <label className="field">
              <span className="field__label">{t('board.fanout.style')}</span>
              <select
                className="field__control"
                value={style}
                data-testid="fanout-style"
                onChange={(event) => {
                  const value = STYLES.find((s) => s === event.target.value);
                  if (value !== undefined) {
                    setStyle(value);
                  }
                }}
              >
                {STYLES.map((s) => (
                  <option key={s} value={s}>
                    {t(`board.fanout.styles.${s}`)}
                  </option>
                ))}
              </select>
            </label>
            <label className="field">
              <span className="field__label">{t('board.fanout.via')}</span>
              <select
                className="field__control"
                value={via}
                data-testid="fanout-via"
                onChange={(event) => {
                  const value = event.target.value;
                  if (value === 'through' || value === 'micro') {
                    setVia(value);
                  }
                }}
              >
                <option value="through">{t('board.viaTypes.through')}</option>
                <option value="micro">{t('board.viaTypes.micro')}</option>
              </select>
            </label>
            <CheckInput
              label={t('board.fanout.thermal')}
              checked={thermal}
              testId="fanout-thermal"
              onSave={setThermal}
            />
          </div>
          {advanced && (
            <div className="board-form board-form--grid" data-testid="fanout-sizes">
              <CheckInput
                label={t('board.fanout.ownSizes')}
                checked={sizes !== null}
                testId="fanout-own-sizes"
                onSave={(own) => {
                  setSizes(own ? { diameter: 600_000, drill: 300_000, width: 200_000 } : null);
                }}
              />
              {sizes !== null && (
                <>
                  <LengthInput
                    label={t('board.fanout.diameter')}
                    value={sizes.diameter}
                    units={units}
                    min={1}
                    testId="fanout-diameter"
                    onSave={(diameter) => {
                      setSizes({ ...sizes, diameter });
                    }}
                  />
                  <LengthInput
                    label={t('board.fanout.drill')}
                    value={sizes.drill}
                    units={units}
                    min={1}
                    testId="fanout-drill"
                    onSave={(drill) => {
                      setSizes({ ...sizes, drill });
                    }}
                  />
                  <LengthInput
                    label={t('board.fanout.width')}
                    value={sizes.width}
                    units={units}
                    min={1}
                    testId="fanout-width"
                    onSave={(width) => {
                      setSizes({ ...sizes, width });
                    }}
                  />
                </>
              )}
            </div>
          )}
          {problem !== null && (
            <p className="field__error" role="alert" data-testid="fanout-problem">
              {problem}
            </p>
          )}
          {preview !== null && (
            <div data-testid="fanout-summary">
              <table className="board-table">
                <thead>
                  <tr>
                    <th>{t('board.fanout.part')}</th>
                    <th>{t('board.fanout.package')}</th>
                    <th>{t('board.fanout.dogBones')}</th>
                    <th>{t('board.fanout.inPad')}</th>
                    <th>{t('board.fanout.thermalVias')}</th>
                  </tr>
                </thead>
                <tbody>
                  {preview.parts.map((part) => (
                    <tr key={part.designator} data-testid={`fanout-part-${part.designator}`}>
                      <td>{part.designator}</td>
                      <td>{t(`board.fanout.packages.${part.package}`)}</td>
                      <td>{part.dogBones}</td>
                      <td>{part.inPad}</td>
                      <td>{part.thermal}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="field__hint">
                {skipped.length === 0
                  ? t('board.fanout.allPads')
                  : t('board.fanout.skipped', {
                      list: skipped
                        .map(
                          (reason) =>
                            `${String(preview.reasons[reason] ?? 0)} ${t(`board.fanout.reasons.${reason}` as MessageKey)}`,
                        )
                        .join(', '),
                    })}
              </p>
            </div>
          )}
        </>
      )}
    </Modal>
  );
}
