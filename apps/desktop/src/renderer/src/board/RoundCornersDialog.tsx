/**
 * Round corners: replaces the corners of routed tracks by arcs that touch
 * both segments, or turns arcs back into corners. The tracks are the
 * selected ones, every track of their nets or the whole board; the summary
 * says how many corners get the radius, a smaller one or none.
 */
import { useEffect, useState, type ReactNode } from 'react';

import type { Units } from '@shared/project';

import { Modal } from '../components/Modal';
import { LengthInput } from '../libedit/fields';
import { useProject } from '../project/ProjectProvider';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';
import { routingArcs } from './stores';

type Scope = 'selection' | 'nets' | 'board';

interface RoundReply {
  readonly rounded: number;
  readonly reduced: number;
  readonly kept: number;
  readonly sharpened: number;
  readonly removed: number;
  readonly added: number;
  readonly select?: readonly string[];
}

export function RoundCornersDialog({
  doc,
  units,
  tracks,
  onApplied,
  onClose,
}: {
  readonly doc: string;
  readonly units: Units;
  /** The selected tracks. */
  readonly tracks: readonly string[];
  readonly onApplied: (select: readonly string[]) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine } = useAppState();
  const { notify } = useProject();
  const [radius, setRadius] = useState(() => routingArcs.get().radius);
  const [scope, setScope] = useState<Scope>(tracks.length > 0 ? 'selection' : 'board');
  const [preview, setPreview] = useState<RoundReply | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    engine
      .call<RoundReply>('pcb.roundCorners', { doc, ids: tracks, scope, radius })
      .then((reply) => {
        if (!cancelled) {
          setPreview(reply);
        }
      })
      .catch(() => {
        if (!cancelled) {
          setPreview(null);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [engine, doc, tracks, scope, radius]);

  const run = (sharpen: boolean): void => {
    setBusy(true);
    engine
      .call<RoundReply>('pcb.roundCorners', {
        doc,
        ids: tracks,
        scope,
        apply: true,
        ...(sharpen ? { sharpen: true } : { radius }),
      })
      .then((reply) => {
        notify(
          sharpen
            ? t('board.roundCorners.sharpened', { count: reply.sharpened })
            : t('board.roundCorners.done', { count: reply.rounded + reply.reduced }),
        );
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

  const corners = preview === null ? 0 : preview.rounded + preview.reduced;
  return (
    <Modal
      title={t('board.roundCorners.title')}
      onClose={onClose}
      testId="round-corners-dialog"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('board.cancel')}
          </button>
          <button
            type="button"
            className="button"
            disabled={busy}
            data-testid="round-corners-sharpen"
            onClick={() => {
              run(true);
            }}
          >
            {t('board.roundCorners.sharpen')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={busy || corners === 0}
            data-testid="round-corners-apply"
            onClick={() => {
              run(false);
            }}
          >
            {t('board.roundCorners.apply')}
          </button>
        </>
      }
    >
      <p className="field__hint">{t('board.roundCorners.hint')}</p>
      <div className="board-form">
        <label className="field">
          <span className="field__label">{t('board.roundCorners.scope')}</span>
          <select
            className="field__control"
            value={scope}
            data-testid="round-corners-scope"
            onChange={(event) => {
              const value = event.target.value;
              if (value === 'selection' || value === 'nets' || value === 'board') {
                setScope(value);
              }
            }}
          >
            <option value="selection" disabled={tracks.length === 0}>
              {t('board.roundCorners.scopes.selection', { count: tracks.length })}
            </option>
            <option value="nets" disabled={tracks.length === 0}>
              {t('board.roundCorners.scopes.nets')}
            </option>
            <option value="board">{t('board.roundCorners.scopes.board')}</option>
          </select>
        </label>
        <LengthInput
          label={t('board.roundCorners.radius')}
          value={radius}
          units={units}
          min={10_000}
          testId="round-corners-radius"
          onSave={setRadius}
        />
      </div>
      <p className="field__hint" data-testid="round-corners-summary">
        {preview === null
          ? '…'
          : t('board.roundCorners.summary', {
              rounded: preview.rounded,
              reduced: preview.reduced,
              kept: preview.kept,
            })}
      </p>
    </Modal>
  );
}
