/**
 * Search and browse the base library: search field, kind tabs, filters,
 * a virtualized result list and the details of the selected entry.
 */
import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
  type ReactNode,
} from 'react';

import type { MessageKey } from '@shared/i18n';
import type { LibraryKind } from '@shared/library';

import { Icon } from '../components/Icon';
import { useAppState } from '../state';
import { favoriteParts, recentParts } from './favorites';
import { parseSi } from './si';
import { LibraryDetails } from './LibraryDetails';
import { PartDetails } from './PartDetails';
import type { CategoryCount, EntrySummary, Facet, SearchQuery, SearchResult } from './types';
import { VirtualList } from './VirtualList';

const ROW_HEIGHT = 44;
/** The catalog's own lists in the category tree. */
const FAVORITES = '@favorites';
const RECENT = '@recent';
/** `part`: the part catalog (symbols by category, with their packages). */
type BrowseKind = LibraryKind | 'all' | 'part';
const KINDS: readonly BrowseKind[] = ['part', 'all', 'symbol', 'footprint', 'model'];

export interface BrowseFilters {
  readonly text: string;
  readonly kind: BrowseKind;
  /** Part category (`*`: every part). */
  readonly category: string;
  readonly libraries: readonly string[];
  readonly mounting: string;
  readonly withModel: boolean;
  readonly duplicates: boolean;
  readonly includeMerged: boolean;
  /** Parametric filters of the part catalog, as typed (`2`, `500m`, `3.3`). */
  readonly params: Readonly<Record<ParamKey, string>>;
}

type ParamKey =
  | 'pinsMin'
  | 'pinsMax'
  | 'package'
  | 'partMounting'
  | 'voltageMin'
  | 'voltageMax'
  | 'currentMin'
  | 'currentMax';

const NO_PARAMS: Readonly<Record<ParamKey, string>> = {
  pinsMin: '',
  pinsMax: '',
  package: '',
  partMounting: '',
  voltageMin: '',
  voltageMax: '',
  currentMin: '',
  currentMax: '',
};

/** The parametric filters as query fields (only those given). */
function paramQuery(params: Readonly<Record<ParamKey, string>>): Record<string, number | string> {
  const out: Record<string, number | string> = {};
  for (const key of ['pinsMin', 'pinsMax'] as const) {
    const value = parseSi(params[key]);
    if (value !== undefined) {
      out[key] = Math.round(value);
    }
  }
  for (const key of ['voltageMin', 'voltageMax', 'currentMin', 'currentMax'] as const) {
    const value = parseSi(params[key]);
    if (value !== undefined) {
      out[key] = value;
    }
  }
  if (params.package.trim() !== '') {
    out['package'] = params.package.trim();
  }
  if (params.partMounting !== '') {
    out['partMounting'] = params.partMounting;
  }
  return out;
}

export const EMPTY_FILTERS: BrowseFilters = {
  text: '',
  kind: 'part',
  category: '*',
  libraries: [],
  mounting: '',
  withModel: false,
  duplicates: false,
  includeMerged: false,
  params: NO_PARAMS,
};

function useDebounced<T>(value: T, delayMs: number): T {
  const [debounced, setDebounced] = useState(value);
  useEffect(() => {
    const timer = setTimeout(() => {
      setDebounced(value);
    }, delayMs);
    return () => {
      clearTimeout(timer);
    };
  }, [value, delayMs]);
  return debounced;
}

export function LibraryBrowser({
  filters,
  onFilters,
  selected,
  onSelect,
  release,
  version,
  onPlaced,
}: {
  /** A part is being placed on the schematic (the library closes). */
  readonly onPlaced: () => void;
  readonly filters: BrowseFilters;
  readonly onFilters: (filters: BrowseFilters) => void;
  readonly selected: number | null;
  readonly onSelect: (id: number | null) => void;
  readonly release: string | null;
  /** Changes when the index changes (rebuild, install, decision). */
  readonly version: number;
}): ReactNode {
  const { engine, t, snapshot } = useAppState();
  const text = useDebounced(filters.text, 120);
  const [result, setResult] = useState<SearchResult | null>(null);
  const [facetState, setFacetState] = useState<{ kind: string; list: readonly Facet[] } | null>(
    null,
  );
  const facets = facetState?.kind === filters.kind ? facetState.list : [];
  const [libraryFilter, setLibraryFilter] = useState('');

  const parts = filters.kind === 'part';
  const favorites = useSyncExternalStore(favoriteParts.subscribe, favoriteParts.get);
  const recent = useSyncExternalStore(recentParts.subscribe, recentParts.get);
  const list =
    parts && filters.category === FAVORITES
      ? favorites
      : parts && filters.category === RECENT
        ? recent
        : null;
  const query = useMemo<Omit<SearchQuery, 'offset' | 'limit'>>(
    () => ({
      text,
      ...(filters.kind === 'all'
        ? {}
        : filters.kind === 'part'
          ? list !== null
            ? // An empty list matches nothing (no name is empty).
              { kind: 'symbol' as const, names: list.length > 0 ? list : [''] }
            : {
                kind: 'symbol' as const,
                category: filters.category === '' ? '*' : filters.category,
                ...paramQuery(filters.params),
              }
          : { kind: filters.kind }),
      libraries: filters.libraries,
      ...(filters.mounting === '' ? {} : { mounting: filters.mounting }),
      withModel: filters.withModel,
      duplicates: filters.duplicates,
      includeMerged: filters.includeMerged,
    }),
    [
      text,
      list,
      filters.kind,
      filters.category,
      filters.libraries,
      filters.mounting,
      filters.withModel,
      filters.duplicates,
      filters.includeMerged,
      filters.params,
    ],
  );
  const queryKey = `${JSON.stringify(query)}#${version.toString()}`;

  // The first page tells the total; the list fetches the rest itself.
  useEffect(() => {
    let cancelled = false;
    void engine.call<SearchResult>('library.search', { ...query, offset: 0, limit: 1 }).then(
      (reply) => {
        if (!cancelled) {
          setResult(reply);
        }
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, [engine, query, version]);

  useEffect(() => {
    const kind = filters.kind;
    if (kind === 'all' || kind === 'part') {
      return undefined;
    }
    let cancelled = false;
    void engine.call<Facet[]>('library.facets', { kind }).then(
      (reply) => {
        if (!cancelled) {
          setFacetState({ kind, list: reply });
        }
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, [engine, filters.kind, version]);

  const fetchPage = useCallback(
    async (offset: number, limit: number) => {
      const reply = await engine.call<SearchResult>('library.search', { ...query, offset, limit });
      return reply.items;
    },
    [engine, query],
  );

  const set = (patch: Partial<BrowseFilters>): void => {
    onFilters({ ...filters, ...patch });
  };
  const shownFacets = facets.filter((facet) =>
    facet.library.toLowerCase().includes(libraryFilter.toLowerCase()),
  );
  const filtered =
    filters.libraries.length > 0 ||
    filters.mounting !== '' ||
    filters.withModel ||
    filters.duplicates ||
    filters.includeMerged;

  return (
    <div className="library-browser">
      <aside className="library-filters" aria-label={t('library.filters')}>
        <div className="library-kinds" role="tablist">
          {KINDS.map((kind) => (
            <button
              key={kind}
              type="button"
              role="tab"
              aria-selected={filters.kind === kind}
              className={`library-kinds__item${filters.kind === kind ? ' library-kinds__item--active' : ''}`}
              data-testid={`library-kind-${kind}`}
              onClick={() => {
                set({ kind, libraries: [], mounting: '', withModel: false, category: '*' });
              }}
            >
              {t(`library.kinds.${kind}`)}
            </button>
          ))}
        </div>
        {parts && (
          <CategoryTree
            selected={filters.category === '' ? '*' : filters.category}
            favorites={favorites.length}
            recent={recent.length}
            version={version}
            onSelect={(category) => {
              set({ category });
            }}
          />
        )}
        {parts && (
          <ParamFilters
            params={filters.params}
            onChange={(params) => {
              set({ params });
            }}
          />
        )}
        {filters.kind === 'footprint' && (
          <label className="field">
            <span className="field__label">{t('library.mounting')}</span>
            <select
              className="field__control"
              value={filters.mounting}
              data-testid="library-mounting"
              onChange={(event) => {
                set({ mounting: event.target.value });
              }}
            >
              <option value="">{t('library.mountingAny')}</option>
              <option value="smd">{t('library.mountings.smd')}</option>
              <option value="tht">{t('library.mountings.tht')}</option>
              <option value="other">{t('library.mountings.other')}</option>
            </select>
          </label>
        )}
        {filters.kind === 'footprint' && (
          <label className="checkbox">
            <input
              type="checkbox"
              checked={filters.withModel}
              data-testid="library-with-model"
              onChange={(event) => {
                set({ withModel: event.target.checked });
              }}
            />
            {t('library.withModel')}
          </label>
        )}
        {!parts && (
          <label className="checkbox">
            <input
              type="checkbox"
              checked={filters.duplicates}
              data-testid="library-only-duplicates"
              onChange={(event) => {
                set({ duplicates: event.target.checked });
              }}
            />
            {t('library.onlyDuplicates')}
          </label>
        )}
        {!parts && (
          <label className="checkbox">
            <input
              type="checkbox"
              checked={filters.includeMerged}
              data-testid="library-show-merged"
              onChange={(event) => {
                set({ includeMerged: event.target.checked });
              }}
            />
            {t('library.showMerged')}
          </label>
        )}
        {filters.kind !== 'all' && !parts && facets.length > 0 && (
          <div className="library-facets">
            <span className="field__label">{t('library.libraries')}</span>
            <input
              className="field__control"
              placeholder={t('library.filterLibraries')}
              aria-label={t('library.filterLibraries')}
              value={libraryFilter}
              data-testid="library-facet-filter"
              onChange={(event) => {
                setLibraryFilter(event.target.value);
              }}
            />
            <ul className="library-facets__list" data-testid="library-facets">
              {shownFacets.map((facet) => {
                const checked = filters.libraries.includes(facet.library);
                return (
                  <li key={facet.library}>
                    <label className="checkbox">
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => {
                          set({
                            libraries: checked
                              ? filters.libraries.filter((l) => l !== facet.library)
                              : [...filters.libraries, facet.library],
                          });
                        }}
                      />
                      <span className="library-facets__name">{facet.library}</span>
                      <span className="library-facets__count">{facet.count}</span>
                    </label>
                  </li>
                );
              })}
            </ul>
          </div>
        )}
        {filtered && (
          <button
            type="button"
            className="link-button"
            onClick={() => {
              set({
                libraries: [],
                mounting: '',
                withModel: false,
                duplicates: false,
                includeMerged: false,
              });
            }}
          >
            {t('library.clearFilters')}
          </button>
        )}
      </aside>
      <section className="library-results">
        <div className="library-search">
          <Icon name="search" size={18} />
          <input
            className="library-search__input"
            type="search"
            // The search field is the first thing to use in the library.
            autoFocus
            placeholder={t(parts ? 'library.partsPlaceholder' : 'library.searchPlaceholder')}
            aria-label={t(parts ? 'library.partsPlaceholder' : 'library.searchPlaceholder')}
            value={filters.text}
            // The last search stays; typing replaces it.
            onFocus={(event) => {
              event.currentTarget.select();
            }}
            data-testid="library-search"
            onChange={(event) => {
              set({ text: event.target.value });
            }}
          />
        </div>
        <p className="library-results__count" data-testid="library-count">
          {result === null
            ? t('library.loading')
            : t(result.total === 1 ? 'library.resultsOne' : 'library.results', {
                count: new Intl.NumberFormat(snapshot.language).format(result.total),
                ms: result.elapsedMs.toFixed(1),
              })}
        </p>
        <VirtualList<EntrySummary>
          total={result?.total ?? 0}
          rowHeight={ROW_HEIGHT}
          key={queryKey}
          fetchPage={fetchPage}
          rowKey={(item) => item.id}
          selected={selected}
          label={t('library.title')}
          testId="library-list"
          empty={<p className="dialog__text dialog__text--muted">{t('library.noResults')}</p>}
          onSelect={(item) => {
            onSelect(item.id);
          }}
          renderRow={(item) => (
            <div className="library-row" data-name={`${item.library}:${item.name}`}>
              {!parts && (
                <span className={`library-kind library-kind--${item.kind}`}>
                  {t(`library.kindOne.${item.kind}`)}
                </span>
              )}
              <span className="library-row__text">
                <span className="library-row__name">
                  {item.name}
                  <span className="library-row__library">{item.library}</span>
                </span>
                <span className="library-row__description">
                  {parts && item.package !== ''
                    ? `${item.package.split(':').pop() ?? ''} · ${item.description}`
                    : item.description}
                </span>
              </span>
              {item.groups > 0 && (
                <span className="library-row__badge" title={t('library.fields.groups')}>
                  <Icon name="duplicate" size={14} />
                </span>
              )}
            </div>
          )}
        />
      </section>
      <section className="library-side">
        {selected === null ? (
          <p className="library-details library-details--empty">{t('library.selectHint')}</p>
        ) : parts ? (
          <PartDetails key={selected} id={selected} release={release} onPlaced={onPlaced} />
        ) : (
          <LibraryDetails key={selected} id={selected} release={release} onSelect={onSelect} />
        )}
      </section>
    </div>
  );
}

/**
 * The categories of the part catalog as a tree: the main groups always,
 * the children of the chosen branch.
 */
function CategoryTree({
  selected,
  favorites,
  recent,
  version,
  onSelect,
}: {
  readonly selected: string;
  /** Number of favourite and recently used parts. */
  readonly favorites: number;
  readonly recent: number;
  readonly version: number;
  readonly onSelect: (category: string) => void;
}): ReactNode {
  const { engine, t, snapshot } = useAppState();
  const [categories, setCategories] = useState<readonly CategoryCount[]>([]);
  useEffect(() => {
    let cancelled = false;
    void engine.call<CategoryCount[]>('library.categories', {}).then(
      (reply) => {
        if (!cancelled) {
          setCategories(reply);
        }
      },
      () => undefined,
    );
    return () => {
      cancelled = true;
    };
  }, [engine, version]);
  const total = categories
    .filter((c) => !c.path.includes('/'))
    .reduce((sum, c) => sum + c.count, 0);
  // A child shows when its parent is the chosen category or above it.
  const shown = categories.filter((c) => {
    const parent = c.path.includes('/') ? c.path.slice(0, c.path.lastIndexOf('/')) : null;
    return parent === null || selected === parent || selected.startsWith(`${parent}/`);
  });
  const label = (path: string): string => {
    const key = `library.categories.${path}` as MessageKey;
    const text = t(key);
    return text === key ? (path.split('/').pop() ?? path) : text;
  };
  const row = (path: string, text: string, count: number, depth: number): ReactNode => (
    <li key={path}>
      <button
        type="button"
        className={`category-tree__item${selected === path ? ' category-tree__item--active' : ''}`}
        style={{ paddingInlineStart: `${(8 + depth * 14).toString()}px` }}
        aria-current={selected === path}
        data-testid={`library-category-${path}`}
        onClick={() => {
          onSelect(path);
        }}
      >
        <span className="category-tree__name">{text}</span>
        <span className="category-tree__count">
          {new Intl.NumberFormat(snapshot.language).format(count)}
        </span>
      </button>
    </li>
  );
  return (
    <nav className="category-tree" aria-label={t('library.kinds.part')}>
      <ul data-testid="library-categories">
        {row(FAVORITES, `★ ${t('library.favorites')}`, favorites, 0)}
        {row(RECENT, t('library.recent'), recent, 0)}
        {row('*', t('library.categories.all'), total, 0)}
        {shown.map((c) => row(c.path, label(c.path), c.count, c.path.split('/').length - 1))}
      </ul>
    </nav>
  );
}

/** The parametric filters of the part catalog. */
function ParamFilters({
  params,
  onChange,
}: {
  readonly params: Readonly<Record<ParamKey, string>>;
  readonly onChange: (params: Readonly<Record<ParamKey, string>>) => void;
}): ReactNode {
  const { t } = useAppState();
  const set = (key: ParamKey, value: string): void => {
    onChange({ ...params, [key]: value });
  };
  const used = Object.values(params).some((value) => value !== '');
  const range = (label: string, unit: string, min: ParamKey, max: ParamKey): ReactNode => (
    <div className="param-filter__range">
      <span className="field__label">{label}</span>
      <input
        className="field__control"
        value={params[min]}
        placeholder={t('library.params.from')}
        aria-label={`${label} ${t('library.params.from')}`}
        data-testid={`library-param-${min}`}
        onChange={(event) => {
          set(min, event.target.value);
        }}
      />
      <span aria-hidden="true">–</span>
      <input
        className="field__control"
        value={params[max]}
        placeholder={t('library.params.to')}
        aria-label={`${label} ${t('library.params.to')}`}
        data-testid={`library-param-${max}`}
        onChange={(event) => {
          set(max, event.target.value);
        }}
      />
      <span className="param-filter__unit">{unit}</span>
    </div>
  );
  return (
    <details className="param-filter" open={used} data-testid="library-params">
      <summary className="field__label">{t('library.params.title')}</summary>
      {range(t('library.params.pins'), '', 'pinsMin', 'pinsMax')}
      <label className="field">
        <span className="field__label">{t('library.params.package')}</span>
        <input
          className="field__control"
          value={params.package}
          placeholder={t('library.params.packageExample')}
          data-testid="library-param-package"
          onChange={(event) => {
            set('package', event.target.value);
          }}
        />
      </label>
      <label className="field">
        <span className="field__label">{t('library.mounting')}</span>
        <select
          className="field__control"
          value={params.partMounting}
          data-testid="library-param-mounting"
          onChange={(event) => {
            set('partMounting', event.target.value);
          }}
        >
          <option value="">{t('library.mountingAny')}</option>
          <option value="smd">{t('library.mountings.smd')}</option>
          <option value="tht">{t('library.mountings.tht')}</option>
        </select>
      </label>
      {range(t('library.params.voltage'), 'V', 'voltageMin', 'voltageMax')}
      {range(t('library.params.current'), 'A', 'currentMin', 'currentMax')}
      <p className="field__hint">{t('library.params.hint')}</p>
      {used && (
        <button
          type="button"
          className="link-button"
          data-testid="library-params-clear"
          onClick={() => {
            onChange(NO_PARAMS);
          }}
        >
          {t('library.params.clear')}
        </button>
      )}
    </details>
  );
}
