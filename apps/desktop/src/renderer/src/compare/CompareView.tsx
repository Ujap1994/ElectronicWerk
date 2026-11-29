import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from 'react';

import type { FileRevision } from '@shared/api';
import type { MessageKey } from '@shared/i18n';
import { isEngineEvent, type DocumentSummary } from '@shared/project';

import { Icon } from '../components/Icon';
import { useProject } from '../project/ProjectProvider';
import { useAppState } from '../state';
import { useDarkScheme } from '../use-dark-scheme';
import { ViewerController } from '../viewer/controller';
import { loadCanvasFont } from '../viewer/glyph-atlas';
import type { SceneReply } from '../viewer/types';

/** A version of the document as the user chose it. */
type Version =
  | { readonly kind: 'current' }
  | { readonly kind: 'saved' }
  | { readonly kind: 'file'; readonly path: string }
  | { readonly kind: 'revision'; readonly oid: string; readonly label: string };

type Status = 'added' | 'removed' | 'changed';

interface Entry {
  readonly status: Status;
  readonly kind: string;
  readonly id: string;
  readonly label: string;
  readonly fields?: readonly string[];
  readonly bounds?: readonly [number, number, number, number];
  readonly baseBounds?: readonly [number, number, number, number];
}

interface Result {
  readonly entries: readonly Entry[];
  readonly properties: readonly string[];
  readonly counts: Readonly<Record<Status, number>>;
}

const STATUSES: readonly Status[] = ['removed', 'changed', 'added'];

const KINDS = new Set([
  'footprint',
  'track',
  'via',
  'zone',
  'net',
  'text',
  'shape',
  'dimension',
  'room',
  'group',
  'mechanical',
  'symbol',
  'wire',
  'bus',
  'busEntry',
  'junction',
  'label',
  'powerPort',
  'noConnect',
  'sheet',
  'picture',
]);

/** The value of a version in the version selects. */
function versionKey(version: Version): string {
  switch (version.kind) {
    case 'current':
    case 'saved':
      return version.kind;
    case 'file':
      return `file:${version.path}`;
    case 'revision':
      return `rev:${version.oid}`;
  }
}

function VersionSelect({
  label,
  value,
  revisions,
  allowCurrent,
  testId,
  onChange,
}: {
  readonly label: string;
  readonly value: Version;
  readonly revisions: readonly FileRevision[];
  readonly allowCurrent: boolean;
  readonly testId: string;
  readonly onChange: (key: string) => void;
}): ReactNode {
  const { t, snapshot } = useAppState();
  const format = new Intl.DateTimeFormat(snapshot.language, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
  return (
    <label className="field compare-view__version">
      <span className="field__label">{label}</span>
      <select
        className="field__control compare-view__select"
        value={versionKey(value)}
        data-testid={testId}
        onChange={(event) => {
          onChange(event.target.value);
        }}
      >
        {allowCurrent && <option value="current">{t('exchange.compare.versions.current')}</option>}
        <option value="saved">{t('exchange.compare.versions.saved')}</option>
        {value.kind === 'file' && (
          <option value={versionKey(value)}>
            {t('exchange.compare.chosenFile', {
              name: value.path.split(/[\\/]/u).pop() ?? value.path,
            })}
          </option>
        )}
        <option value="file">{t('exchange.compare.versions.file')}</option>
        {revisions.length > 0 && (
          <optgroup label={t('exchange.compare.revisions')}>
            {revisions.map((revision) => (
              <option key={revision.oid} value={`rev:${revision.oid}`}>
                {t('exchange.compare.revision', {
                  date: format.format(new Date(revision.date)),
                  message: `${revision.oid.slice(0, 7)} ${revision.message}`,
                })}
              </option>
            ))}
          </optgroup>
        )}
      </select>
    </label>
  );
}

/** Boxes of the differences over the drawing. */
function Marks({
  controller,
  entries,
  selected,
}: {
  readonly controller: ViewerController;
  readonly entries: readonly Entry[];
  readonly selected: string | null;
}): ReactNode {
  // Redrawn whenever the view moves.
  useSyncExternalStore(controller.subscribeView, controller.view);
  const rect = (b: readonly [number, number, number, number]): [number, number, number, number] => {
    const [ax, ay] = controller.screenOf([b[0], b[1]]);
    const [bx, by] = controller.screenOf([b[2], b[3]]);
    const pad = 3;
    return [
      Math.min(ax, bx) - pad,
      Math.min(ay, by) - pad,
      Math.abs(bx - ax) + 2 * pad,
      Math.abs(by - ay) + 2 * pad,
    ];
  };
  return (
    <svg className="compare-view__marks" aria-hidden="true" data-testid="compare-marks">
      {entries.map((entry) => {
        const boxes: {
          key: string;
          box: readonly [number, number, number, number];
          was: boolean;
        }[] = [];
        if (entry.bounds !== undefined) {
          boxes.push({ key: 'now', box: entry.bounds, was: false });
        }
        if (entry.baseBounds !== undefined) {
          boxes.push({ key: 'was', box: entry.baseBounds, was: true });
        }
        return boxes.map(({ key, box, was }) => {
          const [x, y, w, h] = rect(box);
          return (
            <rect
              key={`${entry.id}-${key}`}
              className={`compare-view__mark compare-view__mark--${entry.status}${
                was ? ' compare-view__mark--was' : ''
              }${entry.id === selected ? ' compare-view__mark--selected' : ''}`}
              x={x}
              y={y}
              width={w}
              height={h}
              rx={3}
              data-status={entry.status}
            />
          );
        });
      })}
    </svg>
  );
}

/**
 * Two versions of a schematic or board side by side in one drawing: the
 * newer one, with what was added, changed and removed marked in colour and
 * listed next to it.
 */
export function CompareView({ document }: { readonly document: DocumentSummary }): ReactNode {
  const { t, engine } = useAppState();
  const { project } = useProject();
  const dark = useDarkScheme();
  const controller = useMemo(() => new ViewerController(), []);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const [base, setBase] = useState<Version>({ kind: 'saved' });
  const [target, setTarget] = useState<Version>({ kind: 'current' });
  const [revisions, setRevisions] = useState<readonly FileRevision[]>([]);
  const [result, setResult] = useState<Result | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState<ReadonlySet<Status>>(() => new Set(STATUSES));
  const [selected, setSelected] = useState<string | null>(null);
  const [sceneReady, setSceneReady] = useState(false);
  const textsRef = useRef(new Map<string, string>());
  const root = project?.path ?? '';

  // The Git history of the file.
  useEffect(() => {
    let cancelled = false;
    if (root === '') {
      return undefined;
    }
    void window.ew.history.log(root, document.path).then((list) => {
      if (!cancelled) {
        setRevisions(list);
      }
    });
    return () => {
      cancelled = true;
    };
  }, [root, document.path]);

  /** A version as the engine reads it. */
  const source = useCallback(
    async (version: Version): Promise<Record<string, unknown>> => {
      switch (version.kind) {
        case 'current':
        case 'saved':
          return { kind: version.kind };
        case 'file':
          return { kind: 'file', path: version.path };
        case 'revision': {
          let text = textsRef.current.get(version.oid);
          if (text === undefined) {
            const read = await window.ew.history.file(root, document.path, version.oid);
            if (read === null) {
              throw new Error(version.label);
            }
            text = read;
            textsRef.current.set(version.oid, text);
          }
          return { kind: 'text', text, label: version.label };
        }
      }
    },
    [root, document.path],
  );

  // The canvas.
  useLayoutEffect(() => {
    const canvas = canvasRef.current;
    const area = areaRef.current;
    if (canvas === null || area === null) {
      return undefined;
    }
    controller.attach(canvas);
    const observer = new ResizeObserver(() => {
      const rect = area.getBoundingClientRect();
      controller.resize(rect.width, rect.height, window.devicePixelRatio);
    });
    observer.observe(area);
    return () => {
      observer.disconnect();
      controller.detach();
    };
  }, [controller]);

  useEffect(() => {
    controller.setTheme(dark ? 'dark' : 'light');
  }, [controller, dark]);

  // The comparison and the drawing of the newer version, again when the
  // document changes.
  useEffect(() => {
    let cancelled = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let first = true;
    const load = async (): Promise<void> => {
      try {
        await loadCanvasFont();
        await engine.whenConnected();
        const [older, newer] = await Promise.all([source(base), source(target)]);
        const next = await engine.call<Result>(
          'compare.documents',
          { doc: document.id, base: older, target: newer },
          120_000,
        );
        const reply = await engine.call<SceneReply>(
          'view.scene',
          { doc: document.id, labels: {}, source: newer },
          120_000,
        );
        if (cancelled) {
          return;
        }
        const memory = first ? null : controller.exportMemory();
        controller.setScene(reply, memory);
        if (first) {
          controller.fitAll(false);
        }
        first = false;
        setSceneReady(true);
        setResult(next);
        setError(null);
      } catch (reason) {
        if (!cancelled) {
          setError(reason instanceof Error ? reason.message : String(reason));
        }
      }
    };
    void load();
    const off = engine.onEvent((event) => {
      if (!isEngineEvent(event)) {
        return;
      }
      clearTimeout(timer);
      timer = setTimeout(() => {
        void load();
      }, 60);
    });
    return () => {
      cancelled = true;
      clearTimeout(timer);
      off();
    };
  }, [engine, controller, document.id, base, target, source]);

  const choose = useCallback(
    async (key: string, set: (version: Version) => void): Promise<void> => {
      if (key === 'current' || key === 'saved') {
        set({ kind: key });
        return;
      }
      if (key === 'file') {
        const path = await window.ew.dialogs.chooseImport('compareFile');
        if (path !== null) {
          set({ kind: 'file', path });
        }
        return;
      }
      if (key.startsWith('file:')) {
        set({ kind: 'file', path: key.slice(5) });
        return;
      }
      const oid = key.slice(4);
      const revision = revisions.find((entry) => entry.oid === oid);
      if (revision !== undefined) {
        set({ kind: 'revision', oid, label: oid.slice(0, 7) });
      }
    },
    [revisions],
  );

  const visible = useMemo(
    () => (result?.entries ?? []).filter((entry) => shown.has(entry.status)),
    [result, shown],
  );

  const goTo = (entry: Entry): void => {
    setSelected(entry.id);
    const box = entry.bounds ?? entry.baseBounds;
    if (box !== undefined) {
      controller.focusOn([(box[0] + box[2]) / 2, (box[1] + box[3]) / 2]);
    }
  };

  const kindLabel = (kind: string): string =>
    KINDS.has(kind) ? t(`exchange.compare.kinds.${kind}` as MessageKey) : kind;

  return (
    <div className="compare-view" data-testid="compare">
      <div className="compare-view__board">
        <div className="compare-view__area" ref={areaRef}>
          <canvas
            ref={canvasRef}
            className="viewer__canvas"
            tabIndex={0}
            aria-label={t('exchange.compare.canvas', { name: document.name })}
            data-testid="compare-canvas"
            data-ready={sceneReady}
          />
          {sceneReady && <Marks controller={controller} entries={visible} selected={selected} />}
          {!sceneReady && error === null && (
            <span className="compare-view__loading">{t('exchange.compare.loading')}</span>
          )}
        </div>
      </div>
      <aside className="compare-view__panel" aria-label={t('exchange.compare.title')}>
        <header className="compare-view__header">
          <h2 className="compare-view__title">{t('exchange.compare.title')}</h2>
          <span className="compare-view__name">{document.name}</span>
        </header>
        <VersionSelect
          label={t('exchange.compare.base')}
          value={base}
          revisions={revisions}
          allowCurrent={false}
          testId="compare-base"
          onChange={(key) => {
            void choose(key, setBase);
          }}
        />
        <VersionSelect
          label={t('exchange.compare.target')}
          value={target}
          revisions={revisions}
          allowCurrent
          testId="compare-target"
          onChange={(key) => {
            void choose(key, setTarget);
          }}
        />
        {revisions.length === 0 && (
          <p className="field__hint" data-testid="compare-no-history">
            {t('exchange.compare.noHistory')}
          </p>
        )}
        {error !== null && (
          <p className="callout callout--warning" data-testid="compare-error">
            <Icon name="warning" />
            <span>{error}</span>
          </p>
        )}
        {result !== null && (
          <>
            <p className="compare-view__summary" data-testid="compare-summary">
              {result.entries.length === 0 && result.properties.length === 0
                ? t('exchange.compare.same')
                : t('exchange.compare.summary', {
                    added: result.counts.added,
                    removed: result.counts.removed,
                    changed: result.counts.changed,
                  })}
            </p>
            {result.properties.length > 0 && (
              <p className="field__hint" data-testid="compare-properties">
                {t('exchange.compare.properties', { list: result.properties.join(', ') })}
              </p>
            )}
            <fieldset className="compare-view__filter">
              <legend className="field__label">{t('exchange.compare.show')}</legend>
              {STATUSES.map((status) => (
                <label
                  key={status}
                  className={`checkbox compare-view__chip compare-view__chip--${status}`}
                >
                  <input
                    type="checkbox"
                    checked={shown.has(status)}
                    data-testid={`compare-show-${status}`}
                    onChange={(event) => {
                      const next = new Set(shown);
                      if (event.target.checked) {
                        next.add(status);
                      } else {
                        next.delete(status);
                      }
                      setShown(next);
                    }}
                  />
                  <span>
                    {t(`exchange.compare.status.${status}`)} ({result.counts[status]})
                  </span>
                </label>
              ))}
            </fieldset>
            <ul className="compare-view__list" data-testid="compare-list">
              {visible.map((entry) => (
                <li key={`${entry.status}-${entry.id}`}>
                  <button
                    type="button"
                    className="compare-view__row"
                    aria-current={entry.id === selected ? 'true' : undefined}
                    data-status={entry.status}
                    data-testid="compare-entry"
                    title={
                      entry.fields !== undefined && entry.fields.length > 0
                        ? t('exchange.compare.fields', { list: entry.fields.join(', ') })
                        : undefined
                    }
                    onClick={() => {
                      goTo(entry);
                    }}
                  >
                    <span className={`compare-view__dot compare-view__dot--${entry.status}`} />
                    <span className="compare-view__kind">{kindLabel(entry.kind)}</span>
                    <span className="compare-view__label">{entry.label}</span>
                    {entry.fields !== undefined && entry.fields.length > 0 && (
                      <span className="compare-view__fields">{entry.fields.join(', ')}</span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          </>
        )}
      </aside>
    </div>
  );
}
