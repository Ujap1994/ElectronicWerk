import {
  useCallback,
  useEffect,
  useState,
  useSyncExternalStore,
  type ReactNode,
  type CSSProperties,
} from 'react';

import type { DocumentSummary } from '@shared/project';

import { LibraryEditor } from '../libedit/LibraryEditor';
import { GerberViewer } from '../outputs/GerberViewer';
import { forgetOutputRuns, OpenGerberContext, OutputJobEditor } from '../outputs/OutputJobEditor';
import { SystemEditor } from '../system/SystemEditor';
import { outputCommands } from '../outputs/stores';
import { refreshProjectGit, sourceControlCommand, useProjectGit } from '../github/stores';
import { historyLabel } from '../project/labels';
import { useProject } from '../project/ProjectProvider';
import { selectionKey, type TreeTarget } from '../project/tree';
import { resetBoardStores } from '../board/stores';
import { resetSchematicStores } from '../schematic/stores';
import { useAppState } from '../state';
import { AssemblyView } from '../assembly/AssemblyView';
import { Board3dView } from '../view3d/Board3dView';
import { open3dCommand, openAssemblyCommand } from '../view3d/stores';
import { CompareView } from '../compare/CompareView';
import { compareCommand } from '../compare/stores';
import {
  Open3dContext,
  OpenAssemblyContext,
  OpenCompareContext,
  OpenDocumentContext,
} from '../viewer/open-context';
import { DocumentDetails } from './DocumentDetails';
import { DocumentViewer, forgetViewMemories } from './DocumentViewer';
import { Icon, type IconName } from './Icon';
import { ProjectTree } from './ProjectTree';
import { Splitter, TREE_WIDTH, usePanelWidth } from './Splitter';
import { PartsTable, partsTableOpen } from '../schematic/PartsTable';
import { PartGeneratorHost } from '../partgen/PartGenerator';

function ToolButton({
  icon,
  label,
  title,
  disabled = false,
  iconOnly = false,
  testId,
  onClick,
}: {
  readonly icon: IconName;
  readonly label: string;
  readonly title?: string;
  readonly disabled?: boolean;
  /** Shows the icon only (the label stays for screen readers). */
  readonly iconOnly?: boolean;
  readonly testId: string;
  readonly onClick: () => void;
}): ReactNode {
  return (
    <button
      type="button"
      className={`toolbar__button${iconOnly ? ' toolbar__button--icon' : ''}`}
      title={title ?? label}
      disabled={disabled}
      data-testid={testId}
      onClick={onClick}
    >
      <Icon name={icon} />
      <span className="toolbar__label">{label}</span>
    </button>
  );
}

/** An open tab: a document or a Gerber view. */
interface OpenTab {
  readonly id: string;
  readonly name: string;
  readonly kind: string;
  readonly document: DocumentSummary | null;
  readonly gerber: { readonly name: string; readonly paths: readonly string[] } | null;
}

const TAB_ICONS: Readonly<Record<string, IconName>> = {
  pcb: 'board',
  library: 'library',
  schematic: 'schematic',
  outputJob: 'output',
  system: 'system',
  gerber: 'layers',
  view3d: 'cube',
  assembly: 'tweezers',
  compare: 'history',
};

/**
 * The open project: toolbar, project tree and details. Increasing
 * `projectView` selects the project properties (menu command).
 */
const SPLIT_KEY = 'ew.layout.split';

function readSplit(): boolean {
  try {
    return window.localStorage.getItem(SPLIT_KEY) === 'true';
  } catch {
    return false;
  }
}

function writeSplit(on: boolean): void {
  try {
    window.localStorage.setItem(SPLIT_KEY, String(on));
  } catch {
    // The choice lasts until the app closes.
  }
}

export function ProjectWorkspace({
  projectView,
  onOpenLibrary,
  onOpenCalculators,
}: {
  readonly projectView: number;
  readonly onOpenLibrary: () => void;
  readonly onOpenCalculators: () => void;
}): ReactNode {
  const { t, appInfo } = useAppState();
  const treeWidth = usePanelWidth(TREE_WIDTH);
  const [split, setSplit] = useState(readSplit);
  const partsTable = useSyncExternalStore(partsTableOpen.subscribe, partsTableOpen.get);
  const {
    project,
    files,
    reloads,
    save,
    undo,
    redo,
    validate,
    archive,
    closeProject,
    addDocument,
  } = useProject();
  const [target, setTarget] = useState<TreeTarget>({ type: 'project' });
  const [shownView, setShownView] = useState(projectView);
  const [tabs, setTabs] = useState<readonly string[]>([]);
  const [gerberTabs, setGerberTabs] = useState<
    Readonly<Record<string, { readonly name: string; readonly paths: readonly string[] }>>
  >({});
  const [activeTab, setActiveTab] = useState<string | null>(null);
  const [shownReloads, setShownReloads] = useState(reloads);
  if (shownView !== projectView) {
    setShownView(projectView);
    setTarget({ type: 'project' });
    setActiveTab(null);
  }
  // After git changed the files (pull, branch switch) the views start over.
  if (shownReloads !== reloads) {
    setShownReloads(reloads);
    setTabs([]);
    setGerberTabs({});
    setActiveTab(null);
  }
  const projectId = project?.id ?? null;
  useEffect(
    () => () => {
      forgetViewMemories();
      forgetOutputRuns();
      resetSchematicStores();
      resetBoardStores();
    },
    [projectId, reloads],
  );

  // The git state follows saves, file changes and the window coming back.
  const manifestPath = project?.manifestPath ?? null;
  const dirty = project?.history.dirty ?? false;
  const fileCount = files.length;
  useEffect(() => {
    if (manifestPath === null) {
      return undefined;
    }
    const timer = setTimeout(() => {
      void refreshProjectGit(manifestPath);
    }, 150);
    return () => {
      clearTimeout(timer);
    };
  }, [manifestPath, dirty, fileCount, reloads]);
  useEffect(() => {
    if (manifestPath === null) {
      return undefined;
    }
    const onFocus = (): void => {
      void refreshProjectGit(manifestPath);
    };
    window.addEventListener('focus', onFocus);
    return () => {
      window.removeEventListener('focus', onFocus);
    };
  }, [manifestPath]);
  const git = useProjectGit();
  const gitChanges =
    git !== null && git.manifestPath === manifestPath ? (git.status?.changes.length ?? 0) : 0;
  const showSourceControl = useCallback(() => {
    setTarget({ type: 'git' });
    setActiveTab(null);
  }, []);
  const githubOn = appInfo.features.github;
  useEffect(() => {
    if (!githubOn) {
      return undefined;
    }
    sourceControlCommand.set(showSourceControl);
    return () => {
      sourceControlCommand.set(null);
    };
  }, [showSourceControl, githubOn]);
  const openDocument = useCallback((document: DocumentSummary) => {
    setTabs((current) => (current.includes(document.id) ? current : [...current, document.id]));
    setActiveTab(document.id);
  }, []);
  const open3d = useCallback((document: DocumentSummary) => {
    const id = `3d:${document.id}`;
    setTabs((current) => (current.includes(id) ? current : [...current, id]));
    setActiveTab(id);
  }, []);
  const openAssembly = useCallback((document: DocumentSummary) => {
    const id = `asm:${document.id}`;
    setTabs((current) => (current.includes(id) ? current : [...current, id]));
    setActiveTab(id);
  }, []);
  const openCompare = useCallback((document: DocumentSummary) => {
    const id = `cmp:${document.id}`;
    setTabs((current) => (current.includes(id) ? current : [...current, id]));
    setActiveTab(id);
  }, []);
  const openGerber = useCallback((name: string, paths: readonly string[]) => {
    const id = `gerber:${name}`;
    setGerberTabs((current) => ({ ...current, [id]: { name, paths } }));
    setTabs((current) => (current.includes(id) ? current : [...current, id]));
    setActiveTab(id);
  }, []);
  const firstJob = project?.documents.find((document) => document.kind === 'outputJob') ?? null;
  const firstBoard = project?.documents.find((document) => document.kind === 'pcb') ?? null;
  useEffect(() => {
    open3dCommand.set(
      firstBoard === null
        ? null
        : () => {
            open3d(firstBoard);
          },
    );
    openAssemblyCommand.set(
      firstBoard === null
        ? null
        : () => {
            openAssembly(firstBoard);
          },
    );
    return () => {
      open3dCommand.set(null);
      openAssemblyCommand.set(null);
    };
  }, [firstBoard, open3d, openAssembly]);
  // The palette compares the open sheet or board, else the first board.
  useEffect(() => {
    const open = project?.documents.find((entry) => entry.id === activeTab);
    const compared =
      open !== undefined && (open.kind === 'pcb' || open.kind === 'schematic') ? open : firstBoard;
    compareCommand.set(
      compared === null
        ? null
        : () => {
            openCompare(compared);
          },
    );
    return () => {
      compareCommand.set(null);
    };
  }, [project, activeTab, firstBoard, openCompare]);
  const jobName = t('defaults.outputJob');
  useEffect(() => {
    outputCommands.set({
      openJob: () => {
        if (firstJob !== null) {
          openDocument(firstJob);
          return;
        }
        void addDocument('outputJob', jobName).then((id) => {
          if (id !== null) {
            setTabs((current) => (current.includes(id) ? current : [...current, id]));
            setActiveTab(id);
          }
        });
      },
      openGerbers: () => {
        void window.ew.dialogs.chooseGerbers().then((paths) => {
          if (paths !== null && paths.length > 0) {
            const first = paths[0] ?? '';
            const name = first.split(/[\\/]/u).pop() ?? first;
            openGerber(name, paths);
          }
        });
      },
    });
    return () => {
      outputCommands.set(null);
    };
  }, [addDocument, firstJob, jobName, openDocument, openGerber]);
  if (project === null) {
    return null;
  }
  // Tabs of removed documents disappear.
  const openTabs = tabs
    .map((id): OpenTab | undefined => {
      const gerber = gerberTabs[id];
      if (gerber !== undefined) {
        return {
          id,
          name: t('outputs.viewer.tab', { name: gerber.name }),
          kind: 'gerber',
          document: null,
          gerber,
        };
      }
      if (id.startsWith('asm:')) {
        const board = project.documents.find((entry) => `asm:${entry.id}` === id);
        return board === undefined
          ? undefined
          : {
              id,
              name: t('assembly.tab', { name: board.name }),
              kind: 'assembly',
              document: board,
              gerber: null,
            };
      }
      if (id.startsWith('cmp:')) {
        const compared = project.documents.find((entry) => `cmp:${entry.id}` === id);
        return compared === undefined
          ? undefined
          : {
              id,
              name: t('exchange.compare.tab', { name: compared.name }),
              kind: 'compare',
              document: compared,
              gerber: null,
            };
      }
      if (id.startsWith('3d:')) {
        const board = project.documents.find((entry) => `3d:${entry.id}` === id);
        return board === undefined
          ? undefined
          : {
              id,
              name: t('view3d.tab', { name: board.name }),
              kind: 'view3d',
              document: board,
              gerber: null,
            };
      }
      const document = project.documents.find((entry) => entry.id === id);
      return document === undefined
        ? undefined
        : { id, name: document.name, kind: document.kind, document, gerber: null };
    })
    .filter((tab) => tab !== undefined);
  const active = openTabs.find((tab) => tab.id === activeTab) ?? null;
  // Split view: a sheet beside its board, or a board beside its top sheet.
  const shown =
    active !== null &&
    active.gerber === null &&
    (active.kind === 'schematic' || active.kind === 'pcb')
      ? active.document
      : null;
  const partner =
    shown === null
      ? null
      : shown.kind === 'schematic'
        ? (project.documents.find((d) => d.kind === 'pcb') ?? null)
        : shown.kind === 'pcb'
          ? (project.documents.find((d) => d.id === project.rootSchematic) ??
            project.documents.find((d) => d.kind === 'schematic') ??
            null)
          : null;
  const splitPartner = split ? partner : null;
  const closeTab = (id: string): void => {
    const index = openTabs.findIndex((document) => document.id === id);
    setTabs((current) => current.filter((entry) => entry !== id));
    if (activeTab === id) {
      const next = openTabs[index + 1] ?? openTabs[index - 1];
      setActiveTab(next === undefined || next.id === id ? null : next.id);
    }
  };
  const { history } = project;
  const mod = appInfo.platform === 'darwin' ? '⌘' : 'Ctrl+';
  const undoTitle =
    history.undoLabel === null
      ? t('project.undo')
      : t('project.undoAction', { action: historyLabel(t, history.undoLabel) });
  const redoTitle =
    history.redoLabel === null
      ? t('project.redo')
      : t('project.redoAction', { action: historyLabel(t, history.redoLabel) });

  return (
    <div className="workspace" data-testid="workspace">
      <header className="toolbar" aria-label={t('project.toolbar')}>
        <div className="toolbar__title">
          <Icon name="project" size={20} className="toolbar__logo" />
          <span className="toolbar__name" data-testid="project-title">
            {project.name}
          </span>
          {project.revision !== '' && <span className="toolbar__revision">{project.revision}</span>}
          <span className="toolbar__state" data-dirty={history.dirty} data-testid="dirty-indicator">
            {history.dirty ? t('project.unsaved') : t('project.allSaved')}
          </span>
        </div>
        <div className="toolbar__group">
          <ToolButton
            icon="save"
            label={t('project.save')}
            title={`${t('project.save')} (${mod}S)`}
            disabled={!history.dirty && !project.needsUpgrade}
            testId="toolbar-save"
            onClick={() => {
              void save();
            }}
          />
          <ToolButton
            icon="undo"
            label={t('project.undo')}
            title={undoTitle}
            disabled={!history.canUndo}
            testId="toolbar-undo"
            onClick={undo}
          />
          <ToolButton
            icon="redo"
            label={t('project.redo')}
            title={redoTitle}
            disabled={!history.canRedo}
            testId="toolbar-redo"
            onClick={redo}
          />
        </div>
        <div className="toolbar__group">
          <ToolButton
            icon="check"
            label={t('project.validate')}
            testId="toolbar-validate"
            onClick={validate}
          />
          <ToolButton
            icon="archive"
            label={t('project.archive')}
            testId="toolbar-archive"
            onClick={() => {
              void archive();
            }}
          />
          <ToolButton
            icon="output"
            label={t('project.outputs')}
            title={t('commands.generateOutputs')}
            testId="toolbar-outputs"
            onClick={() => {
              outputCommands.get()?.openJob();
            }}
          />
        </div>
        <div className="toolbar__group">
          {githubOn && (
            <button
              type="button"
              className="toolbar__button"
              title={t('github.panel.tip')}
              data-testid="toolbar-git"
              onClick={showSourceControl}
            >
              <Icon name="branch" />
              <span className="toolbar__label">{t('github.panel.title')}</span>
              {gitChanges > 0 && (
                <span className="toolbar__badge" data-testid="toolbar-git-count">
                  {gitChanges}
                </span>
              )}
            </button>
          )}
          <ToolButton
            icon="library"
            label={t('library.open')}
            title={`${t('library.open')} (${mod}${appInfo.platform === 'darwin' ? '⇧' : 'Shift+'}L)`}
            testId="toolbar-library"
            iconOnly
            onClick={onOpenLibrary}
          />
          <ToolButton
            icon="calculator"
            label={t('calc.open')}
            title={t('commands.calculators')}
            testId="toolbar-calculators"
            iconOnly
            onClick={onOpenCalculators}
          />
        </div>
        <div className="toolbar__spacer" />
        <ToolButton
          icon="close"
          label={t('project.close')}
          testId="toolbar-close"
          onClick={() => {
            void closeProject();
          }}
        />
      </header>
      <OpenDocumentContext value={openDocument}>
        <Open3dContext value={open3d}>
          <OpenAssemblyContext value={openAssembly}>
            <OpenCompareContext value={openCompare}>
              <OpenGerberContext value={openGerber}>
                <div
                  className="workspace__body"
                  style={{ '--tree-width': `${String(treeWidth)}px` } as CSSProperties}
                >
                  <aside className="workspace__sidebar">
                    <ProjectTree
                      selected={selectionKey(target)}
                      onSelect={(next) => {
                        setTarget(next);
                        if (active !== null) {
                          setActiveTab(null);
                        }
                      }}
                    />
                  </aside>
                  <div className="workspace__main">
                    <Splitter
                      panel={TREE_WIDTH}
                      side="left"
                      label={t('viewer.resizeTree')}
                      testId="tree-splitter"
                    />
                    {openTabs.length > 0 && (
                      <div className="tabs" role="tablist" aria-label={t('viewer.tabs')}>
                        <button
                          type="button"
                          role="tab"
                          className="tabs__tab"
                          aria-selected={active === null}
                          data-testid="tab-details"
                          onClick={() => {
                            setActiveTab(null);
                          }}
                        >
                          <Icon name="info" size={16} />
                          <span>{t('viewer.details')}</span>
                        </button>
                        {openTabs.map((document) => (
                          <div
                            key={document.id}
                            className="tabs__item"
                            data-selected={document.id === active?.id}
                          >
                            <button
                              type="button"
                              role="tab"
                              className="tabs__tab"
                              aria-selected={document.id === active?.id}
                              data-testid={`tab-${document.id}`}
                              onClick={() => {
                                setActiveTab(document.id);
                              }}
                            >
                              <Icon name={TAB_ICONS[document.kind] ?? 'schematic'} size={16} />
                              <span>{document.name}</span>
                            </button>
                            <button
                              type="button"
                              className="tabs__close"
                              aria-label={t('viewer.closeTab', { name: document.name })}
                              title={t('viewer.closeTab', { name: document.name })}
                              data-testid={`tab-close-${document.id}`}
                              onClick={() => {
                                closeTab(document.id);
                              }}
                            >
                              <Icon name="close" size={14} />
                            </button>
                          </div>
                        ))}
                        <span className="tabs__spacer" />
                        {partner !== null && (
                          <button
                            type="button"
                            className="tabs__split"
                            aria-pressed={split}
                            title={t('viewer.splitTip', { name: partner.name })}
                            aria-label={t('viewer.split')}
                            data-testid="split-toggle"
                            onClick={() => {
                              setSplit(!split);
                              writeSplit(!split);
                            }}
                          >
                            <Icon name="views" size={16} />
                            <span>{t('viewer.split')}</span>
                          </button>
                        )}
                      </div>
                    )}
                    {active === null ? (
                      <main className="workspace__details" data-testid="details">
                        <DocumentDetails target={target} />
                      </main>
                    ) : (
                      <main className="workspace__viewer">
                        {active.gerber !== null ? (
                          <GerberViewer
                            key={`${active.id}:${active.gerber.paths.join('|')}`}
                            name={active.gerber.name}
                            paths={active.gerber.paths}
                            units={project.settings.units}
                          />
                        ) : active.document === null ? null : active.kind === 'assembly' ? (
                          <AssemblyView
                            key={active.id}
                            doc={active.document.id}
                            name={active.document.name}
                            onDetach={() => {
                              const board = active.document;
                              if (board !== null) {
                                window.ew.assembly.open(board.id, board.name);
                              }
                            }}
                          />
                        ) : active.kind === 'compare' ? (
                          <CompareView key={active.id} document={active.document} />
                        ) : active.kind === 'view3d' ? (
                          <Board3dView
                            key={active.id}
                            doc={active.document.id}
                            name={active.document.name}
                            onDetach={() => {
                              const board = active.document;
                              if (board !== null) {
                                window.ew.view3d.open(board.id, board.name);
                              }
                            }}
                          />
                        ) : active.document.kind === 'library' ? (
                          <LibraryEditor
                            key={active.id}
                            document={active.document}
                            units={project.settings.units}
                          />
                        ) : active.document.kind === 'outputJob' ? (
                          <OutputJobEditor key={active.id} document={active.document} />
                        ) : active.document.kind === 'system' ? (
                          <SystemEditor key={active.id} document={active.document} />
                        ) : splitPartner !== null ? (
                          <div className="workspace__split" data-testid="split-view">
                            <DocumentViewer
                              key={active.id}
                              document={active.document}
                              units={project.settings.units}
                              compact
                            />
                            <DocumentViewer
                              key={`split:${splitPartner.id}`}
                              document={splitPartner}
                              units={project.settings.units}
                              compact
                            />
                          </div>
                        ) : (
                          <DocumentViewer
                            key={active.id}
                            document={active.document}
                            units={project.settings.units}
                          />
                        )}
                      </main>
                    )}
                  </div>
                </div>
                <PartGeneratorHost />
                {partsTable && (
                  <PartsTable
                    onClose={() => {
                      partsTableOpen.set(false);
                    }}
                  />
                )}
              </OpenGerberContext>
            </OpenCompareContext>
          </OpenAssemblyContext>
        </Open3dContext>
      </OpenDocumentContext>
    </div>
  );
}
