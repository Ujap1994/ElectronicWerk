/**
 * The guided first board: from the schematic to a checked board in five
 * steps that tick themselves off (like the guide of a first schematic).
 */
import { useEffect, useState, useSyncExternalStore, type ReactNode } from 'react';

import { isEngineEvent } from '@shared/project';

import { Icon } from '../components/Icon';
import { useAppState } from '../state';
import { drcState } from './stores';

interface BoardSummary {
  readonly footprints: readonly { readonly onBoard: boolean }[];
  readonly tracks: number;
  readonly zones?: number;
  readonly unrouted: number;
}

const STEPS = ['update', 'place', 'route', 'zone', 'drc'] as const;

export function BoardGuide({
  doc,
  onClose,
}: {
  readonly doc: string;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine } = useAppState();
  const drc = useSyncExternalStore(drcState.subscribe, drcState.get);
  const [board, setBoard] = useState<BoardSummary | null>(null);

  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const load = (): void => {
      void engine.call<BoardSummary>('design.board', { board: doc }).then(
        (summary) => {
          if (!cancelled) {
            setBoard(summary);
          }
        },
        () => undefined,
      );
    };
    load();
    const off = engine.onEvent((event) => {
      if (isEngineEvent(event)) {
        // The summary analyses the connections: not on every keystroke.
        clearTimeout(timer);
        timer = setTimeout(load, 800);
      }
    });
    return () => {
      cancelled = true;
      clearTimeout(timer);
      off();
    };
  }, [engine, doc]);

  const parts = board?.footprints ?? [];
  const report = drc.doc === doc ? drc.report : null;
  // A step counts once the steps it builds on are done (a clean check of a
  // board whose parts lie beside it is no finished board).
  const update = parts.length > 0;
  const place = update && parts.every((part) => part.onBoard);
  const route = place && board?.unrouted === 0;
  const done: Readonly<Record<(typeof STEPS)[number], boolean>> = {
    update,
    place,
    route,
    zone: place && (board?.zones ?? 0) > 0,
    drc: route && report !== null && report.counts.errors === 0 && report.counts.unrouted === 0,
  };
  const all = STEPS.every((step) => done[step]);
  return (
    <aside
      className="guide guide--right"
      aria-label={t('board.guide.title')}
      data-testid="board-guide"
    >
      <header className="popover__header">
        <h2 className="popover__title">{t('board.guide.title')}</h2>
        <button
          type="button"
          className="button button--small button--quiet"
          aria-label={t('board.guide.hide')}
          title={t('board.guide.hide')}
          data-testid="board-guide-close"
          onClick={onClose}
        >
          <Icon name="close" size={14} />
        </button>
      </header>
      <p className="guide__intro">{t('board.guide.intro')}</p>
      <ol className="guide__steps">
        {STEPS.map((step) => (
          <li
            key={step}
            className="guide__step"
            data-done={done[step]}
            data-testid={`board-guide-${step}`}
          >
            <span className="guide__check" aria-hidden="true">
              {done[step] ? <Icon name="check" size={14} /> : null}
            </span>
            <span>{t(`board.guide.steps.${step}`)}</span>
          </li>
        ))}
      </ol>
      {all && <p className="guide__done">{t('board.guide.done')}</p>}
    </aside>
  );
}
