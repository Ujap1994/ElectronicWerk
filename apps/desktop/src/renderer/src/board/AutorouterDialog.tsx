/**
 * Autorouting: the built-in autorouter (a run in the engine's background
 * with its progress, stopped at any time, its result applied as one step)
 * and external autorouters such as Freerouting (the board goes out as a
 * Specctra DSN file, the router's session file (SES) comes back as tracks
 * and vias).
 */
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react';

import { joinPath } from '@shared/project';

import { Icon } from '../components/Icon';
import { Modal } from '../components/Modal';
import { CheckInput, NumberInput } from '../libedit/fields';
import { useProject } from '../project/ProjectProvider';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';
import { layerName } from './BoardToolbar';

interface SessionReply {
  readonly tracks: number;
  readonly vias: number;
  readonly removedTracks: number;
  readonly removedVias: number;
  readonly unknownNets: readonly string[];
  readonly unknownLayers: readonly string[];
}

interface Progress {
  readonly pass: number;
  readonly passes: number;
  readonly routed: number;
  readonly total: number;
}

interface RunResult {
  readonly routed: number;
  readonly total: number;
  readonly failed: readonly { readonly net: string }[];
  readonly tracks: number;
  readonly vias: number;
  readonly removed: number;
  readonly passes: number;
  readonly cancelled: boolean;
  readonly seconds: number;
  readonly select?: readonly string[];
}

interface Status {
  readonly state: 'running' | 'done';
  readonly progress: Progress;
  readonly seconds: number;
  readonly result?: RunResult;
}

type Tab = 'builtin' | 'external';

/** The built-in autorouter: options, progress and result. */
function BuiltIn({
  doc,
  layers,
  nets,
  onApplied,
  onRunning,
}: {
  readonly doc: string;
  readonly layers: readonly string[];
  readonly nets: readonly string[];
  readonly onApplied: (select: readonly string[]) => void;
  readonly onRunning: (job: string | null) => void;
}): ReactNode {
  const { t, engine, snapshot } = useAppState();
  const { notify } = useProject();
  const advanced = snapshot.settings.workMode === 'advanced';
  const [onlySelected, setOnlySelected] = useState(false);
  const [use, setUse] = useState<readonly string[]>(layers);
  const [vias, setVias] = useState(true);
  const [ripup, setRipup] = useState(false);
  const [passes, setPasses] = useState(6);
  const [job, setJob] = useState<string | null>(null);
  const [status, setStatus] = useState<Status | null>(null);
  const [busy, setBusy] = useState(false);
  const timerRef = useRef<number | null>(null);

  const fail = useCallback(
    (error: unknown): void => {
      notify(errorMessage(t, error), 'error');
    },
    [notify, t],
  );

  // Polls the run until it is done.
  useEffect(() => {
    if (job === null) {
      return undefined;
    }
    let stopped = false;
    const poll = (): void => {
      engine
        .call<Status>('pcb.autorouteStatus', { job })
        .then((reply) => {
          if (stopped) {
            return;
          }
          setStatus(reply);
          if (reply.state === 'running') {
            timerRef.current = window.setTimeout(poll, 200);
          } else {
            onRunning(null);
          }
        })
        .catch((error: unknown) => {
          if (!stopped) {
            fail(error);
            setJob(null);
            onRunning(null);
          }
        });
    };
    poll();
    return () => {
      stopped = true;
      if (timerRef.current !== null) {
        window.clearTimeout(timerRef.current);
      }
    };
  }, [engine, job, fail, onRunning]);

  const start = (): void => {
    setBusy(true);
    setStatus(null);
    engine
      .call<{ job: string }>('pcb.autoroute', {
        doc,
        layers: use,
        vias,
        ripup,
        ...(advanced ? { passes } : {}),
        ...(onlySelected && nets.length > 0 ? { nets } : {}),
      })
      .then((reply) => {
        setJob(reply.job);
        onRunning(reply.job);
      })
      .catch(fail)
      .finally(() => {
        setBusy(false);
      });
  };

  const stop = (): void => {
    if (job !== null) {
      engine.call('pcb.autorouteCancel', { job }).catch(fail);
    }
  };

  const apply = (): void => {
    if (job === null) {
      return;
    }
    setBusy(true);
    engine
      .call<RunResult>('pcb.autorouteApply', { job })
      .then((reply) => {
        notify(t('board.autoroute.applied', { routed: reply.routed, total: reply.total }));
        setJob(null);
        setStatus(null);
        onApplied(reply.select ?? []);
      })
      .catch((error: unknown) => {
        fail(error);
        setJob(null);
        setStatus(null);
      })
      .finally(() => {
        setBusy(false);
      });
  };

  const discard = (): void => {
    if (job !== null) {
      engine.call('pcb.autorouteDiscard', { job }).catch(() => undefined);
    }
    setJob(null);
    setStatus(null);
  };

  const running = job !== null && status?.state !== 'done';
  const result = status?.state === 'done' ? status.result : undefined;
  const progress = status?.progress;

  return (
    <div className="autoroute" data-testid="autoroute-builtin">
      <p className="dialog__text">{t('board.autoroute.intro')}</p>
      <div className="board-form board-form--grid">
        <label className="field">
          <span className="field__label">{t('board.autoroute.scope')}</span>
          <select
            className="field__control"
            value={onlySelected ? 'selection' : 'all'}
            disabled={running}
            data-testid="autoroute-scope"
            onChange={(event) => {
              setOnlySelected(event.target.value === 'selection');
            }}
          >
            <option value="all">{t('board.autoroute.all')}</option>
            <option value="selection" disabled={nets.length === 0}>
              {t('board.autoroute.selection', { count: nets.length })}
            </option>
          </select>
        </label>
        <fieldset className="field autoroute__layers" disabled={running}>
          <legend className="field__label">{t('board.autoroute.layers')}</legend>
          {layers.map((layer) => (
            <label key={layer} className="checkbox">
              <input
                type="checkbox"
                checked={use.includes(layer)}
                data-testid={`autoroute-layer-${layer}`}
                onChange={(event) => {
                  setUse(
                    event.target.checked
                      ? layers.filter((l) => l === layer || use.includes(l))
                      : use.filter((l) => l !== layer),
                  );
                }}
              />
              <span>{layerName(t, layer)}</span>
            </label>
          ))}
        </fieldset>
        <CheckInput
          label={t('board.autoroute.vias')}
          checked={vias}
          disabled={running}
          testId="autoroute-vias"
          onSave={setVias}
        />
        <CheckInput
          label={t('board.autoroute.ripup')}
          checked={ripup}
          disabled={running}
          testId="autoroute-ripup"
          onSave={setRipup}
        />
        {advanced && (
          <NumberInput
            label={t('board.autoroute.passes')}
            value={passes}
            integer
            min={0}
            max={50}
            disabled={running}
            testId="autoroute-passes"
            onSave={setPasses}
          />
        )}
      </div>
      {progress !== undefined && running && (
        <div className="autoroute__progress" data-testid="autoroute-progress">
          <progress max={Math.max(1, progress.total)} value={progress.routed} />
          <span>
            {t('board.autoroute.progress', {
              routed: progress.routed,
              total: progress.total,
              pass: progress.pass,
              passes: progress.passes,
            })}
          </span>
        </div>
      )}
      {result !== undefined && (
        <div className="autoroute__result" data-testid="autoroute-result">
          <p>
            {t(result.cancelled ? 'board.autoroute.stopped' : 'board.autoroute.done', {
              routed: result.routed,
              total: result.total,
              vias: result.vias,
              seconds: result.seconds.toFixed(1),
            })}
          </p>
          {result.failed.length > 0 && (
            <p className="field__error" data-testid="autoroute-failed">
              {t('board.autoroute.failed', {
                count: result.failed.length,
                list: [...new Set(result.failed.map((f) => f.net))].slice(0, 12).join(', '),
              })}
            </p>
          )}
        </div>
      )}
      <div className="autoroute__actions">
        {result === undefined ? (
          running ? (
            <button type="button" className="button" data-testid="autoroute-stop" onClick={stop}>
              {t('board.autoroute.stop')}
            </button>
          ) : (
            <button
              type="button"
              className="button button--primary"
              disabled={busy || use.length === 0}
              data-testid="autoroute-start"
              onClick={start}
            >
              <Icon name="track" size={16} />
              {t('board.autoroute.start')}
            </button>
          )
        ) : (
          <>
            <button
              type="button"
              className="button"
              disabled={busy}
              data-testid="autoroute-discard"
              onClick={discard}
            >
              {t('board.autoroute.discard')}
            </button>
            <button
              type="button"
              className="button button--primary"
              disabled={busy || result.tracks + result.vias + result.removed === 0}
              data-testid="autoroute-apply"
              onClick={apply}
            >
              {t('board.autoroute.apply')}
            </button>
          </>
        )}
      </div>
      <p className="callout callout--info">
        <Icon name="info" />
        <span>{t('board.autoroute.hint')}</span>
      </p>
    </div>
  );
}

/** External autorouters through Specctra files. */
function External({ doc }: { readonly doc: string }): ReactNode {
  const { t, engine, appInfo } = useAppState();
  const { project, notify } = useProject();
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [result, setResult] = useState<SessionReply | null>(null);

  const fail = (error: unknown): void => {
    notify(errorMessage(t, error), 'error');
  };

  const exportDsn = async (): Promise<void> => {
    if (project === null) {
      return;
    }
    setBusy(true);
    try {
      const reply = await engine.call<{ file: string; text: string }>('pcb.exportSpecctra', {
        doc,
      });
      const path = await window.ew.dialogs.saveExport(
        'dsn',
        joinPath(project.path, reply.file, appInfo.platform),
        reply.text,
      );
      if (path !== null) {
        setSaved(path);
      }
    } catch (error) {
      fail(error);
    } finally {
      setBusy(false);
    }
  };

  const importSession = async (): Promise<void> => {
    setBusy(true);
    try {
      const path = await window.ew.dialogs.chooseImport('ses');
      if (path !== null) {
        const reply = await engine.call<SessionReply>('pcb.importSession', { doc, path });
        setResult(reply);
        notify(t('board.autorouter.imported', { tracks: reply.tracks, vias: reply.vias }));
      }
    } catch (error) {
      fail(error);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div data-testid="autorouter-external">
      <p className="dialog__text">{t('board.autorouter.intro')}</p>
      <ol className="autorouter__steps">
        <li>
          <div className="autorouter__step">
            <span>{t('board.autorouter.step1')}</span>
            <button
              type="button"
              className="button"
              disabled={busy}
              data-testid="autorouter-export"
              onClick={() => {
                void exportDsn();
              }}
            >
              <Icon name="download" size={16} />
              {t('board.autorouter.export')}
            </button>
          </div>
          {saved !== null && (
            <span className="field__hint" data-testid="autorouter-saved">
              {t('board.autorouter.saved', { path: saved })}
            </span>
          )}
        </li>
        <li>
          <div className="autorouter__step">
            <span>{t('board.autorouter.step2')}</span>
          </div>
        </li>
        <li>
          <div className="autorouter__step">
            <span>{t('board.autorouter.step3')}</span>
            <button
              type="button"
              className="button button--primary"
              disabled={busy}
              data-testid="autorouter-import"
              onClick={() => {
                void importSession();
              }}
            >
              <Icon name="importFile" size={16} />
              {t('board.autorouter.import')}
            </button>
          </div>
          {result !== null && (
            <span className="field__hint" data-testid="autorouter-result">
              {t('board.autorouter.result', {
                tracks: result.tracks,
                vias: result.vias,
                removedTracks: result.removedTracks,
                removedVias: result.removedVias,
              })}
            </span>
          )}
          {result !== null && result.unknownNets.length > 0 && (
            <span className="field__error" data-testid="autorouter-unknown-nets">
              {t('board.autorouter.unknownNets', { list: result.unknownNets.join(', ') })}
            </span>
          )}
          {result !== null && result.unknownLayers.length > 0 && (
            <span className="field__error">
              {t('board.autorouter.unknownLayers', { list: result.unknownLayers.join(', ') })}
            </span>
          )}
        </li>
      </ol>
      <p className="callout callout--info">
        <Icon name="info" />
        <span>{t('board.autorouter.hint')}</span>
      </p>
    </div>
  );
}

export function AutorouterDialog({
  doc,
  layers,
  nets,
  onApplied,
  onClose,
}: {
  readonly doc: string;
  /** Copper layers of the board, from the top. */
  readonly layers: readonly string[];
  /** Nets of the selection. */
  readonly nets: readonly string[];
  readonly onApplied: (select: readonly string[]) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t, engine } = useAppState();
  const [tab, setTab] = useState<Tab>('builtin');
  const runningRef = useRef<string | null>(null);
  const close = (): void => {
    // A run still going is stopped and forgotten.
    if (runningRef.current !== null) {
      engine.call('pcb.autorouteDiscard', { job: runningRef.current }).catch(() => undefined);
    }
    onClose();
  };
  const onRunning = useCallback((job: string | null) => {
    runningRef.current = job;
  }, []);
  return (
    <Modal
      title={t('board.autorouter.dialogTitle')}
      onClose={close}
      testId="autorouter-dialog"
      className="dialog--wide"
      footer={
        <button type="button" className="button" data-testid="autorouter-close" onClick={close}>
          {t('board.autorouter.close')}
        </button>
      }
    >
      <div className="segmented" role="tablist">
        {(['builtin', 'external'] as const).map((value) => (
          <button
            key={value}
            type="button"
            role="tab"
            aria-selected={tab === value}
            className={
              tab === value ? 'segmented__item segmented__item--active' : 'segmented__item'
            }
            data-testid={`autorouter-tab-${value}`}
            onClick={() => {
              setTab(value);
            }}
          >
            {t(`board.autorouter.tabs.${value}`)}
          </button>
        ))}
      </div>
      {tab === 'builtin' ? (
        <BuiltIn
          doc={doc}
          layers={layers}
          nets={nets}
          onApplied={(select) => {
            onApplied(select);
            onClose();
          }}
          onRunning={onRunning}
        />
      ) : (
        <External doc={doc} />
      )}
    </Modal>
  );
}
