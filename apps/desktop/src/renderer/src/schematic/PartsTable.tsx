/**
 * Every part of the schematic in one table: value, footprint, manufacturer,
 * part number, the other fields and the flags. Edits collect in the table
 * and go into the project together, as one undo step (`design.setMany`).
 * Grouped, equal parts share one row: an edit there changes all of them.
 */
import { useEffect, useMemo, useState, type ReactNode } from 'react';

import { Modal } from '../components/Modal';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';
import { Store } from './stores';

/** Opens the parts table (from the toolbar or the command palette). */
export const partsTableOpen = new Store<boolean>(false);

interface Flags {
  readonly dnp?: boolean;
  readonly excludeFromBom?: boolean;
  readonly excludeFromBoard?: boolean;
}

interface Part {
  readonly designator: string;
  readonly value: string;
  readonly symbol: string | null;
  readonly footprint: string | null;
  readonly sheet: string | null;
  readonly properties: Readonly<Record<string, string>>;
  readonly flags: Flags;
}

/** What the user changed of one part. */
interface Change {
  value?: string;
  footprint?: string;
  properties?: Record<string, string>;
  flags?: { dnp?: boolean; excludeFromBom?: boolean; excludeFromBoard?: boolean };
}

type FlagKey = 'dnp' | 'excludeFromBom' | 'excludeFromBoard';

/** The fields shown first, in this order, when parts have them. */
const FIRST_FIELDS = ['Manufacturer', 'MPN'];

/** A part as it is, with the user's changes on top. */
function withChanges(part: Part, changes: ReadonlyMap<string, Change>): Part {
  const change = changes.get(part.designator);
  if (change === undefined) {
    return part;
  }
  return {
    ...part,
    value: change.value ?? part.value,
    footprint: change.footprint ?? part.footprint,
    properties: { ...part.properties, ...change.properties },
    flags: { ...part.flags, ...change.flags },
  };
}

/** `R1, R2, R3, R7` → `R1–R3, R7`. */
export function compactDesignators(designators: readonly string[]): string {
  const parsed = designators.map((d) => {
    const match = /^(.*?)(\d+)$/u.exec(d);
    return match === null
      ? { prefix: d, n: null }
      : { prefix: match[1] ?? '', n: Number(match[2]) };
  });
  const out: string[] = [];
  let i = 0;
  while (i < parsed.length) {
    const start = parsed[i];
    if (start === undefined) {
      break;
    }
    let j = i;
    while (
      start.n !== null &&
      parsed[j + 1] !== undefined &&
      parsed[j + 1]?.prefix === start.prefix &&
      parsed[j + 1]?.n === (parsed[j]?.n ?? 0) + 1
    ) {
      j += 1;
    }
    out.push(
      j - i >= 2
        ? `${designators[i] ?? ''}–${designators[j] ?? ''}`
        : designators.slice(i, j + 1).join(', '),
    );
    i = j + 1;
  }
  return out.join(', ');
}

export function PartsTable({ onClose }: { readonly onClose: () => void }): ReactNode {
  const { t, engine } = useAppState();
  const [parts, setParts] = useState<readonly Part[] | null>(null);
  const [changes, setChanges] = useState<ReadonlyMap<string, Change>>(() => new Map());
  const [grouped, setGrouped] = useState(true);
  const [filter, setFilter] = useState('');
  const [extra, setExtra] = useState<readonly string[]>([]);
  const [newField, setNewField] = useState('');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    void engine.call<{ components: Part[] }>('design.components').then(
      (reply) => {
        if (!cancelled) {
          // Power symbols and flags are no parts.
          setParts(reply.components.filter((part) => !part.designator.startsWith('#')));
        }
      },
      (reason: unknown) => {
        if (!cancelled) {
          setError(errorMessage(t, reason));
        }
      },
    );
    return () => {
      cancelled = true;
    };
  }, [engine, t]);

  const fields = useMemo(() => {
    const found = new Set<string>(extra);
    for (const part of parts ?? []) {
      for (const key of Object.keys(part.properties)) {
        found.add(key);
      }
    }
    const rest = [...found].filter((key) => !FIRST_FIELDS.includes(key)).sort();
    return [...FIRST_FIELDS, ...rest];
  }, [parts, extra]);

  // Rows: one per part, or one per group of equal parts.
  const rows = useMemo(() => {
    const words = filter
      .toLowerCase()
      .split(/\s+/u)
      .filter((w) => w !== '');
    const shown = (parts ?? [])
      .map((part) => withChanges(part, changes))
      .filter((part) => {
        const text = [
          part.designator,
          part.value,
          part.footprint ?? '',
          part.symbol ?? '',
          ...Object.values(part.properties),
        ]
          .join(' ')
          .toLowerCase();
        return words.every((word) => text.includes(word));
      });
    if (!grouped) {
      return shown.map((part) => ({ key: part.designator, members: [part] }));
    }
    const groups = new Map<string, Part[]>();
    for (const part of shown) {
      const key = JSON.stringify([
        part.symbol,
        part.value,
        part.footprint,
        fields.map((f) => part.properties[f] ?? ''),
        part.flags.dnp === true,
        part.flags.excludeFromBom === true,
      ]);
      groups.set(key, [...(groups.get(key) ?? []), part]);
    }
    return [...groups.entries()].map(([key, members]) => ({ key, members }));
  }, [parts, changes, grouped, filter, fields]);

  const change = (designators: readonly string[], patch: (old: Change) => Change): void => {
    const next = new Map(changes);
    for (const designator of designators) {
      next.set(designator, patch(next.get(designator) ?? {}));
    }
    setChanges(next);
  };

  const apply = async (): Promise<void> => {
    if (parts === null) {
      return;
    }
    const list = [...changes.entries()].map(([designator, c]) => {
      const original = parts.find((p) => p.designator === designator);
      const properties: Record<string, string> = {};
      for (const [key, value] of Object.entries(c.properties ?? {})) {
        if ((original?.properties[key] ?? '') !== value) {
          properties[key] = value;
        }
      }
      return {
        designator,
        ...(c.value !== undefined && c.value !== original?.value ? { value: c.value } : {}),
        ...(c.footprint !== undefined && c.footprint !== (original?.footprint ?? '')
          ? { footprint: c.footprint }
          : {}),
        ...(Object.keys(properties).length > 0 ? { properties } : {}),
        ...(c.flags === undefined ? {} : { flags: c.flags }),
      };
    });
    const real = list.filter((entry) => Object.keys(entry).length > 1);
    if (real.length === 0) {
      onClose();
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await engine.call('design.setMany', { parts: real }, 60_000);
      onClose();
    } catch (reason) {
      setError(errorMessage(t, reason));
    } finally {
      setBusy(false);
    }
  };

  const edited = [...changes.keys()].length;
  const text = (
    row: { members: readonly Part[] },
    column: string,
    read: (part: Part) => string,
    write: (old: Change, value: string) => Change,
  ): ReactNode => {
    const values = new Set(row.members.map(read));
    const first = row.members[0];
    const value = values.size === 1 && first !== undefined ? read(first) : '';
    const dirty = row.members.some((part) => changes.has(part.designator));
    return (
      <input
        className="parts-table__input"
        value={value}
        placeholder={values.size > 1 ? t('schematic.partsTable.mixed') : ''}
        aria-label={`${column} ${row.members.map((p) => p.designator).join(', ')}`}
        data-dirty={dirty}
        data-testid={`parts-${column}-${first?.designator ?? ''}`}
        onChange={(event) => {
          const next = event.target.value;
          change(
            row.members.map((p) => p.designator),
            (old) => write(old, next),
          );
        }}
      />
    );
  };
  const flag = (row: { members: readonly Part[] }, key: FlagKey): ReactNode => {
    const on = row.members.every((part) => part.flags[key] === true);
    const first = row.members[0];
    return (
      <input
        type="checkbox"
        checked={on}
        aria-label={`${t(`schematic.partsTable.${key}`)} ${row.members.map((p) => p.designator).join(', ')}`}
        data-testid={`parts-${key}-${first?.designator ?? ''}`}
        onChange={(event) => {
          const checked = event.target.checked;
          change(
            row.members.map((p) => p.designator),
            (old) => ({ ...old, flags: { ...old.flags, [key]: checked } }),
          );
        }}
      />
    );
  };

  return (
    <Modal
      title={t('schematic.partsTable.title')}
      testId="parts-table"
      className="dialog--full"
      onClose={onClose}
      footer={
        <>
          <span className="dialog__footer-start field__hint">
            {edited === 0
              ? t('schematic.partsTable.hint')
              : t('schematic.partsTable.edited', { count: edited })}
          </span>
          <button type="button" className="button" onClick={onClose}>
            {t('schematic.partsTable.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={busy || edited === 0}
            data-testid="parts-table-apply"
            onClick={() => {
              void apply();
            }}
          >
            {t('schematic.partsTable.apply')}
          </button>
        </>
      }
    >
      <div className="parts-table__bar">
        <input
          className="field__control parts-table__filter"
          type="search"
          value={filter}
          placeholder={t('schematic.partsTable.filter')}
          aria-label={t('schematic.partsTable.filter')}
          data-testid="parts-table-filter"
          onChange={(event) => {
            setFilter(event.target.value);
          }}
        />
        <label className="checkbox">
          <input
            type="checkbox"
            checked={grouped}
            data-testid="parts-table-grouped"
            onChange={(event) => {
              setGrouped(event.target.checked);
            }}
          />
          {t('schematic.partsTable.grouped')}
        </label>
        <span className="parts-table__spacer" />
        <input
          className="field__control parts-table__new-field"
          value={newField}
          placeholder={t('schematic.partsTable.newField')}
          aria-label={t('schematic.partsTable.newField')}
          data-testid="parts-table-new-field"
          onChange={(event) => {
            setNewField(event.target.value);
          }}
        />
        <button
          type="button"
          className="button button--small"
          disabled={newField.trim() === '' || fields.includes(newField.trim())}
          data-testid="parts-table-add-field"
          onClick={() => {
            setExtra([...extra, newField.trim()]);
            setNewField('');
          }}
        >
          {t('schematic.partsTable.addField')}
        </button>
      </div>
      {error !== null && (
        <p className="callout callout--error" role="alert" data-testid="parts-table-error">
          {error}
        </p>
      )}
      {parts === null ? (
        <p className="dialog__text dialog__text--muted">{t('library.loading')}</p>
      ) : (
        <div className="parts-table__scroll">
          <table className="parts-table" data-testid="parts-table-rows">
            <thead>
              <tr>
                <th className="parts-table__th">{t('schematic.partsTable.designators')}</th>
                <th className="parts-table__th">{t('schematic.partsTable.count')}</th>
                <th className="parts-table__th">{t('schematic.properties.value')}</th>
                <th className="parts-table__th">{t('schematic.properties.footprint')}</th>
                {fields.map((field) => (
                  <th key={field} className="parts-table__th">
                    {field}
                  </th>
                ))}
                <th className="parts-table__th">{t('schematic.partsTable.dnp')}</th>
                <th className="parts-table__th">{t('schematic.partsTable.excludeFromBom')}</th>
                <th className="parts-table__th">{t('schematic.partsTable.sheet')}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((row) => (
                <tr key={row.key}>
                  <td className="parts-table__td parts-table__designators">
                    {compactDesignators(row.members.map((p) => p.designator))}
                  </td>
                  <td className="parts-table__td parts-table__count">{row.members.length}</td>
                  <td className="parts-table__td">
                    {text(
                      row,
                      'value',
                      (p) => p.value,
                      (old, value) => ({ ...old, value }),
                    )}
                  </td>
                  <td className="parts-table__td">
                    {text(
                      row,
                      'footprint',
                      (p) => p.footprint ?? '',
                      (old, footprint) => ({ ...old, footprint }),
                    )}
                  </td>
                  {fields.map((field) => (
                    <td key={field} className="parts-table__td">
                      {text(
                        row,
                        field,
                        (p) => p.properties[field] ?? '',
                        (old, value) => ({
                          ...old,
                          properties: { ...old.properties, [field]: value },
                        }),
                      )}
                    </td>
                  ))}
                  <td className="parts-table__td parts-table__flag">{flag(row, 'dnp')}</td>
                  <td className="parts-table__td parts-table__flag">
                    {flag(row, 'excludeFromBom')}
                  </td>
                  <td className="parts-table__td parts-table__sheet">
                    {[...new Set(row.members.map((p) => p.sheet ?? ''))].join(', ')}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
    </Modal>
  );
}
