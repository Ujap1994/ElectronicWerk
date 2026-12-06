import { useEffect, useState, type ReactNode } from 'react';

import type { MessageKey } from '@shared/i18n';
import type { ProbeResult } from '@shared/project';
import { DOCS_URL } from '@shared/links';
import type { RecentProject } from '@shared/recent';

import { cloneOpen } from '../github/stores';
import { useProject } from '../project/ProjectProvider';
import { useAppState } from '../state';
import { Icon } from './Icon';

interface Action {
  readonly id: string;
  readonly title: MessageKey;
  readonly hint: MessageKey;
  /** Version that brings the action, for actions not available yet. */
  readonly availableIn: string | null;
  readonly icon: ReactNode;
}

const ACTIONS: readonly Action[] = [
  {
    id: 'new-project',
    title: 'start.newProject',
    hint: 'start.newProjectHint',
    availableIn: null,
    icon: <path d="M12 5v14M5 12h14" />,
  },
  {
    id: 'open-project',
    title: 'start.openProject',
    hint: 'start.openProjectHint',
    availableIn: null,
    icon: <path d="M3 7h6l2 2h10v10H3zM3 7V5h6" />,
  },
  {
    id: 'open-github',
    title: 'start.openGithub',
    hint: 'start.openGithubHint',
    availableIn: null,
    icon: (
      <path d="M9 19c-4 1.5-4-2-6-2.5M15 21v-3.5a3 3 0 0 0-.9-2.4c3-.3 6-1.5 6-6.6a5.2 5.2 0 0 0-1.4-3.6 4.8 4.8 0 0 0-.1-3.6s-1.1-.3-3.6 1.4a12.4 12.4 0 0 0-6.6 0C5.9 1 4.8 1.3 4.8 1.3a4.8 4.8 0 0 0-.1 3.6A5.2 5.2 0 0 0 3.3 8.5c0 5.1 3 6.3 6 6.6a3 3 0 0 0-.9 2.4V21" />
    ),
  },
  {
    id: 'import-kicad',
    title: 'start.importKicad',
    hint: 'start.importKicadHint',
    availableIn: null,
    icon: <path d="M12 4v11m0 0-4-4m4 4 4-4M4 20h16" />,
  },
  {
    id: 'import-eagle',
    title: 'start.importEagle',
    hint: 'start.importEagleHint',
    availableIn: null,
    icon: <path d="M12 4v11m0 0-4-4m4 4 4-4M4 20h16M4 4h4" />,
  },
  {
    id: 'import-gerber',
    title: 'start.importGerber',
    hint: 'start.importGerberHint',
    availableIn: null,
    icon: <path d="M4 4h16v16H4zM8 8h3v3H8zM13 13h3v3h-3zM11 9.5h4v3.5" />,
  },
  {
    id: 'library',
    title: 'library.open',
    hint: 'library.openHint',
    availableIn: null,
    icon: <path d="M4 4h4v16H4zM10 4h4v16h-4zM16 5l3.5-1 2.5 15.5-3.5 1z" />,
  },
];

function RestartNotice(): ReactNode {
  const { t, engineStatus } = useAppState();
  const [dismissed, setDismissed] = useState(0);
  if (engineStatus.restarts === 0 || dismissed === engineStatus.restarts) {
    return null;
  }
  return (
    <div className="notice" role="status" data-testid="engine-restarted">
      <span>{t('engine.restartedNotice')}</span>
      <button
        type="button"
        className="notice__close"
        aria-label={t('settings.close')}
        onClick={() => {
          setDismissed(engineStatus.restarts);
        }}
      >
        ×
      </button>
    </div>
  );
}

/** Recent projects, each checked with the engine (exists? unsaved work?). */
function RecentProjects(): ReactNode {
  const { t, engine, engineStatus, snapshot } = useAppState();
  const { openProject } = useProject();
  const [recent, setRecent] = useState<readonly RecentProject[]>([]);
  const [probes, setProbes] = useState<Readonly<Record<string, ProbeResult>>>({});

  useEffect(() => {
    const unsubscribe = window.ew.projects.onRecentChanged((state) => {
      setRecent(state.projects);
    });
    void window.ew.projects.recent().then((state) => {
      setRecent(state.projects);
    });
    return unsubscribe;
  }, []);

  useEffect(() => {
    if (engineStatus.state !== 'running' || recent.length === 0) {
      return undefined;
    }
    let cancelled = false;
    void engine.whenConnected().then(async () => {
      const entries = await Promise.all(
        recent.map(async (project) => {
          const probe = await engine
            .call<ProbeResult>('project.probe', { path: project.manifestPath })
            .catch((): ProbeResult => ({ exists: true }));
          return [project.manifestPath, probe] as const;
        }),
      );
      if (!cancelled) {
        setProbes(Object.fromEntries(entries));
      }
    });
    return () => {
      cancelled = true;
    };
  }, [engine, engineStatus.state, engineStatus.generation, recent]);

  if (recent.length === 0) {
    return <p className="start__empty">{t('start.recentEmpty')}</p>;
  }
  const dateFormat = new Intl.DateTimeFormat(snapshot.language, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
  return (
    <>
      <ul className="recent" data-testid="recent-list">
        {recent.map((project) => {
          const probe = probes[project.manifestPath];
          const missing = probe?.exists === false;
          return (
            <li key={project.manifestPath} className="recent__item" data-missing={missing}>
              <button
                type="button"
                className="recent__open"
                disabled={missing}
                data-testid="recent-open"
                onClick={() => {
                  void openProject(project.manifestPath);
                }}
              >
                <Icon name="project" size={20} />
                <span className="recent__text">
                  <span className="recent__name">{probe?.name ?? project.name}</span>
                  <span className="recent__path">{project.manifestPath}</span>
                </span>
                {missing && <span className="pill pill--muted">{t('start.recentMissing')}</span>}
                {probe?.hasRecovery === true && (
                  <span className="pill pill--warning" data-testid="recent-recovery">
                    {t('start.recentRecovery')}
                  </span>
                )}
                <span className="recent__date">
                  {t('start.recentOpened', { date: dateFormat.format(new Date(project.openedAt)) })}
                </span>
              </button>
              <button
                type="button"
                className="icon-button recent__remove"
                aria-label={t('start.recentRemove', { name: project.name })}
                title={t('start.recentRemove', { name: project.name })}
                onClick={() => {
                  void window.ew.projects.removeRecent(project.manifestPath);
                }}
              >
                <Icon name="close" size={14} />
              </button>
            </li>
          );
        })}
      </ul>
      <button
        type="button"
        className="button button--small start__clear"
        onClick={() => {
          void window.ew.projects.clearRecent();
        }}
      >
        {t('start.recentClear')}
      </button>
    </>
  );
}

export function StartScreen({ onOpenLibrary }: { readonly onOpenLibrary: () => void }): ReactNode {
  const { t, appInfo } = useAppState();
  const actions = appInfo.features.github
    ? ACTIONS
    : ACTIONS.filter((action) => action.id !== 'open-github');
  const { newProject, openProject, startKicadImport, startEagleImport, startGerberImport } =
    useProject();
  const run: Readonly<Record<string, () => void>> = {
    library: onOpenLibrary,
    'new-project': newProject,
    'open-project': () => {
      void openProject();
    },
    'open-github': () => {
      cloneOpen.set(true);
    },
    'import-kicad': () => {
      void startKicadImport();
    },
    'import-eagle': () => {
      void startEagleImport();
    },
    'import-gerber': () => {
      void startGerberImport();
    },
  };
  return (
    <section className="start" aria-labelledby="start-title">
      <RestartNotice />
      <header className="start__header">
        <img className="start__logo" src="./favicon.svg" alt="" width={64} height={64} />
        <div>
          <h1 id="start-title" className="start__title">
            {t('start.title')}
          </h1>
          <p className="start__subtitle">{t('start.subtitle')}</p>
        </div>
      </header>

      <ul className="start__actions">
        {actions.map((action) => (
          <li key={action.id}>
            <button
              type="button"
              className="action-card"
              disabled={action.availableIn !== null}
              data-testid={action.id}
              onClick={run[action.id]}
            >
              <svg className="action-card__icon" viewBox="0 0 24 24" aria-hidden="true">
                {action.icon}
              </svg>
              <span className="action-card__title">{t(action.title)}</span>
              <span className="action-card__hint">{t(action.hint)}</span>
              {action.availableIn !== null && (
                <span className="action-card__badge">
                  {t('start.comingIn', { version: action.availableIn })}
                </span>
              )}
            </button>
          </li>
        ))}
      </ul>

      <section className="start__learn" aria-labelledby="learn-title">
        <h2 id="learn-title" className="start__section-title">
          {t('start.learnTitle')}
        </h2>
        <ul className="learn">
          <li>
            <button
              type="button"
              className="learn__item"
              data-testid="learn-tutorial"
              onClick={() => {
                window.ew.app.openExternal(`${DOCS_URL}guide/tutorial`);
              }}
            >
              <Icon name="guide" size={20} />
              <span className="learn__text">
                <span className="learn__title">{t('start.tutorial')}</span>
                <span className="learn__hint">{t('start.tutorialHint')}</span>
              </span>
            </button>
          </li>
          <li>
            <button
              type="button"
              className="learn__item"
              data-testid="learn-docs"
              onClick={() => {
                window.ew.app.openExternal(DOCS_URL);
              }}
            >
              <Icon name="info" size={20} />
              <span className="learn__text">
                <span className="learn__title">{t('start.docs')}</span>
                <span className="learn__hint">{t('start.docsHint')}</span>
              </span>
            </button>
          </li>
          <li className="learn__item learn__item--static">
            <Icon name="pointer" size={20} />
            <span className="learn__text">
              <span className="learn__title">{t('start.keys')}</span>
              <span className="learn__hint">{t('start.keysHint')}</span>
            </span>
          </li>
        </ul>
      </section>
      <section className="start__recent" aria-labelledby="recent-title">
        <h2 id="recent-title" className="start__section-title">
          {t('start.recentTitle')}
        </h2>
        <RecentProjects />
      </section>
    </section>
  );
}
