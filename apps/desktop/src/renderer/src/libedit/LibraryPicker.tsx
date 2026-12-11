/**
 * Picks a symbol or footprint of the installed base library for the library
 * editors: the "From the library" buttons next to the symbol and footprint
 * fields and the "Copy from the library" start of a new item. The caller
 * copies the chosen entry into the project library (see `copyFromLibrary`).
 */
import { useEffect, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

import { Icon } from '../components/Icon';
import { Modal } from '../components/Modal';
import { useProject } from '../project/ProjectProvider';
import { ScenePreview } from '../library/ScenePreview';
import type { EntryDetails, EntrySummary, LibraryStatus, SearchResult } from '../library/types';
import { openCatalog } from '../library/stores';
import { useAppState } from '../state';
import type { EngineClient } from '../engine-client';

export type PickKind = 'symbol' | 'footprint';

/** Results shown at most; a more precise search finds the rest. */
const LIMIT = 80;

export function LibraryPicker({
  kind,
  title,
  confirm,
  onPick,
  onClose,
}: {
  readonly kind: PickKind;
  readonly title: string;
  readonly confirm: string;
  /** The chosen entry (with its definition). */
  readonly onPick: (entry: EntryDetails) => Promise<void> | void;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine } = useAppState();
  const [ready, setReady] = useState<boolean | null>(null);
  const [query, setQuery] = useState('');
  const [result, setResult] = useState<{ query: string; reply: SearchResult } | null>(null);
  const [chosen, setChosen] = useState<EntrySummary | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void engine.call<LibraryStatus>('library.status').then(
      (status) => {
        if (!cancelled) {
          setReady(status.installed);
        }
      },
      () => {
        if (!cancelled) {
          setReady(false);
        }
      },
    );
    return () => {
      cancelled = true;
    };
  }, [engine]);

  useEffect(() => {
    if (ready !== true) {
      return undefined;
    }
    let cancelled = false;
    const timer = setTimeout(() => {
      void engine
        .call<SearchResult>('library.search', { text: query, kind, offset: 0, limit: LIMIT })
        .then(
          (reply) => {
            if (!cancelled) {
              setResult({ query, reply });
            }
          },
          () => undefined,
        );
    }, 120);
    return () => {
      cancelled = true;
      clearTimeout(timer);
    };
  }, [engine, ready, kind, query]);

  const items = result?.reply.items ?? [];
  const current = chosen !== null && items.some((item) => item.id === chosen.id) ? chosen : null;

  const take = async (entry: EntrySummary | null): Promise<void> => {
    if (entry === null || busy) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const details = await engine.call<EntryDetails>('library.get', { id: entry.id });
      await onPick(details);
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : String(reason));
      setBusy(false);
    }
  };

  const move = (step: number): void => {
    if (items.length === 0) {
      return;
    }
    const at = current === null ? -1 : items.findIndex((item) => item.id === current.id);
    const next = items[Math.min(Math.max(at + step, 0), items.length - 1)] ?? null;
    setChosen(next);
    if (next !== null) {
      document
        .querySelector(`[data-testid="picker-item-${String(next.id)}"]`)
        ?.scrollIntoView({ block: 'nearest' });
    }
  };

  return (
    <Modal
      title={title}
      onClose={onClose}
      testId="library-picker"
      className="dialog--wide"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('tree.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={current === null || busy}
            data-testid="picker-confirm"
            onClick={() => {
              void take(current);
            }}
          >
            {confirm}
          </button>
        </>
      }
    >
      {ready === false ? (
        <div className="picker__empty">
          <p className="dialog__text">{t('libedit.picker.noLibrary')}</p>
          <button
            type="button"
            className="button"
            onClick={() => {
              onClose();
              openCatalog();
            }}
          >
            {t('libedit.picker.openLibrary')}
          </button>
        </div>
      ) : (
        <div className="chooser">
          <div className="chooser__list">
            <input
              className="chooser__search"
              value={query}
              autoFocus
              spellCheck={false}
              placeholder={t(`libedit.picker.search.${kind}`)}
              aria-label={t(`libedit.picker.search.${kind}`)}
              data-testid="picker-search"
              onChange={(event) => {
                setQuery(event.target.value);
              }}
              onKeyDown={(event) => {
                if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                  event.preventDefault();
                  move(event.key === 'ArrowDown' ? 1 : -1);
                } else if (event.key === 'Enter') {
                  event.preventDefault();
                  void take(current ?? items[0] ?? null);
                }
              }}
            />
            <p className="chooser__meta" data-testid="picker-count">
              {result === null
                ? t('library.loading')
                : result.reply.total > items.length
                  ? t('libedit.picker.more', { shown: items.length, total: result.reply.total })
                  : t('libedit.picker.count', { count: result.reply.total })}
            </p>
            <ul className="chooser__items" data-testid="picker-items">
              {items.map((item) => (
                <li key={item.id}>
                  <button
                    type="button"
                    className="chooser__item"
                    aria-pressed={current?.id === item.id}
                    data-testid={`picker-item-${String(item.id)}`}
                    data-name={item.name}
                    onClick={() => {
                      setChosen(item);
                    }}
                    onDoubleClick={() => {
                      void take(item);
                    }}
                  >
                    <span className="chooser__name">{item.name}</span>
                    <span className="chooser__meta">{item.library}</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
          <div className="chooser__detail">
            {current === null ? (
              <p className="chooser__empty">{t('libedit.picker.hint')}</p>
            ) : (
              <>
                <p className="chooser__title">{current.name}</p>
                <p className="chooser__meta">
                  {current.library}
                  {' · '}
                  {kind === 'symbol'
                    ? t('libedit.picker.pins', { count: current.pins })
                    : t('libedit.picker.pads', { count: current.pins })}
                </p>
                <ScenePreview
                  id={current.id}
                  label={current.name}
                  compact
                  plain={kind === 'footprint'}
                  testId="picker-preview"
                />
                {current.description !== '' && (
                  <p className="chooser__description">{current.description}</p>
                )}
              </>
            )}
            {error !== null && (
              <p className="callout callout--error" role="alert">
                {error}
              </p>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}

/**
 * Copies a base library entry into a project library under `name` (its own
 * name by default) and returns the name it has there. An item of that name
 * that is already in the library is used as it is.
 */
export async function copyFromLibrary(
  engine: EngineClient,
  doc: string,
  entry: EntryDetails,
  taken: readonly string[],
  name: string = entry.name,
): Promise<{ readonly name: string; readonly existing: boolean }> {
  if (taken.includes(name)) {
    return { name, existing: true };
  }
  if (entry.definition === null) {
    throw new Error(`${entry.name}: no definition`);
  }
  // A new id: the same entry may be copied under several names.
  const def: Record<string, unknown> = { ...entry.definition };
  delete def['id'];
  const reply = await engine.call<{ name: string }>('libedit.create', {
    doc,
    kind: entry.kind,
    name,
    def,
  });
  return { name: reply.name, existing: false };
}

/**
 * A button next to a symbol or footprint field: picks an entry of the base
 * library, copies it into the project library `doc` and hands its name on.
 */
export function FromLibraryButton({
  doc,
  kind,
  taken,
  testId,
  onPicked,
}: {
  readonly doc: string;
  readonly kind: PickKind;
  /** Names already in the project library. */
  readonly taken: readonly string[];
  readonly testId: string;
  readonly onPicked: (name: string) => void;
}): ReactNode {
  const { t, engine } = useAppState();
  const { notify } = useProject();
  const [open, setOpen] = useState(false);
  const label = t(`libedit.picker.from.${kind}`);
  return (
    <>
      <button
        type="button"
        className="button button--small button--quiet"
        title={label}
        aria-label={label}
        data-testid={testId}
        onClick={() => {
          setOpen(true);
        }}
      >
        <Icon name="library" size={14} />
      </button>
      {/* In the body: the button sits in a field's label, which would
          otherwise take the clicks inside the dialog. */}
      {open &&
        createPortal(
          <LibraryPicker
            kind={kind}
            title={label}
            confirm={t('libedit.picker.use')}
            onClose={() => {
              setOpen(false);
            }}
            onPick={async (entry) => {
              const copied = await copyFromLibrary(engine, doc, entry, taken);
              notify(
                t(copied.existing ? 'libedit.picker.existing' : 'libedit.picker.copied', {
                  name: copied.name,
                }),
              );
              setOpen(false);
              onPicked(copied.name);
            }}
          />,
          document.body,
        )}
    </>
  );
}
