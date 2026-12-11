/**
 * Dialogs of the library editor: a new item (empty, a box around a pin
 * list, a copy from the base library), a name for a copied or renamed item,
 * deleting.
 */
import { useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

import { Icon, type IconName } from '../components/Icon';
import { Modal } from '../components/Modal';
import type { EntryDetails } from '../library/types';
import { useAppState } from '../state';
import { LibraryPicker } from './LibraryPicker';
import { parsePinList } from './pinlist';
import type { LibraryKind, Usage } from './types';

/** How a new item starts. */
export type NewStart =
  | { readonly type: 'empty' }
  | {
      readonly type: 'box';
      readonly pins: readonly { number: string; name: string; kind: string }[];
    }
  | { readonly type: 'library'; readonly entry: EntryDetails }
  | { readonly type: 'wizard' };

type StartType = NewStart['type'];

const START_ICONS: Readonly<Record<StartType, IconName>> = {
  empty: 'plus',
  box: 'table',
  library: 'library',
  wizard: 'wand',
};

const STARTS: Readonly<Record<LibraryKind, readonly StartType[]>> = {
  symbol: ['empty', 'box', 'library'],
  footprint: ['empty', 'wizard', 'library'],
  component: ['empty'],
};

/**
 * A new symbol, footprint or component: its name and how it starts. The
 * footprint wizard has a dialog of its own (`onCreate` gets `wizard`).
 */
export function NewItemDialog({
  kind,
  taken,
  onCreate,
  onClose,
}: {
  readonly kind: LibraryKind;
  readonly taken: readonly string[];
  readonly onCreate: (name: string, start: NewStart) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t } = useAppState();
  const [name, setName] = useState('');
  const [start, setStart] = useState<StartType>('empty');
  const [pinText, setPinText] = useState('');
  const [entry, setEntry] = useState<EntryDetails | null>(null);
  const [picking, setPicking] = useState(false);
  const parsed = parsePinList(pinText, 'passive');
  const trimmed = name.trim();
  const needsName = start !== 'wizard';
  const problem = !needsName
    ? null
    : trimmed === ''
      ? t('libedit.dialogs.nameEmpty')
      : taken.includes(trimmed)
        ? t('libedit.dialogs.nameTaken')
        : null;
  const blocked =
    problem !== null ||
    (start === 'box' && parsed.pins.length === 0) ||
    (start === 'library' && entry === null);
  const submit = (): void => {
    if (blocked) {
      return;
    }
    switch (start) {
      case 'box':
        onCreate(trimmed, { type: 'box', pins: parsed.pins });
        break;
      case 'library':
        if (entry !== null) {
          onCreate(trimmed, { type: 'library', entry });
        }
        break;
      case 'wizard':
        onCreate('', { type: 'wizard' });
        break;
      case 'empty':
        onCreate(trimmed, { type: 'empty' });
    }
  };
  const starts = STARTS[kind];
  return (
    <Modal
      title={t('libedit.dialogs.newTitle', { kind: t(`libedit.kind.${kind}`) })}
      onClose={onClose}
      testId="libedit-name-dialog"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('tree.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={blocked}
            data-testid="libedit-name-confirm"
            onClick={submit}
          >
            {start === 'wizard' ? t('libedit.start.openWizard') : t('libedit.dialogs.create')}
          </button>
        </>
      }
    >
      {starts.length > 1 && (
        <div
          className="choice-grid new-item__starts"
          role="radiogroup"
          aria-label={t('libedit.start.label')}
          data-testid="libedit-start"
        >
          {starts.map((option) => (
            <label
              key={option}
              className="choice"
              data-selected={start === option}
              data-testid={`libedit-start-${option}`}
            >
              <input
                type="radio"
                name="libedit-start"
                checked={start === option}
                onChange={() => {
                  setStart(option);
                  if (option === 'library' && entry === null) {
                    setPicking(true);
                  }
                }}
              />
              <Icon name={START_ICONS[option]} size={20} />
              <span className="choice__title">{t(`libedit.start.${option}`)}</span>
              <span className="choice__hint">{t(`libedit.start.${option}Hint.${kind}`)}</span>
            </label>
          ))}
        </div>
      )}
      {needsName && (
        <label className="field">
          <span className="field__label">{t('libedit.dialogs.nameLabel')}</span>
          <input
            className="field__control"
            value={name}
            autoFocus
            spellCheck={false}
            aria-invalid={problem !== null}
            data-testid="libedit-name-input"
            onChange={(event) => {
              setName(event.target.value);
            }}
            onKeyDown={(event) => {
              if (event.key === 'Enter') {
                submit();
              }
            }}
          />
          {problem !== null && trimmed !== '' && <span className="field__error">{problem}</span>}
        </label>
      )}
      {start === 'box' && (
        <label className="field">
          <span className="field__label">{t('libedit.paste.text')}</span>
          <textarea
            className="field__control item-table__paste"
            value={pinText}
            rows={8}
            spellCheck={false}
            placeholder={'1\tVCC\tW\n2\tGND\tW\n3\tSDA\tB\n4\tSCL\tI'}
            data-testid="libedit-start-pins"
            onChange={(event) => {
              setPinText(event.target.value);
            }}
          />
          <span className="field__hint">
            {parsed.pins.length > 0
              ? t('libedit.start.boxCount', { count: parsed.pins.length })
              : t('libedit.paste.hint')}
          </span>
        </label>
      )}
      {start === 'library' && (
        <p className="new-item__chosen">
          {entry === null ? (
            <span className="dialog__text--muted">{t('libedit.start.nothingChosen')}</span>
          ) : (
            <span data-testid="libedit-start-chosen">
              {t('libedit.start.chosen', { name: entry.name, library: entry.library })}
            </span>
          )}
          <button
            type="button"
            className="button button--small"
            data-testid="libedit-start-choose"
            onClick={() => {
              setPicking(true);
            }}
          >
            {t('libedit.start.choose')}
          </button>
        </p>
      )}
      {picking &&
        kind !== 'component' &&
        createPortal(
          <LibraryPicker
            kind={kind}
            title={t(`libedit.picker.from.${kind}`)}
            confirm={t('libedit.picker.choose')}
            onClose={() => {
              setPicking(false);
            }}
            onPick={(picked) => {
              setEntry(picked);
              if (name.trim() === '' || (entry !== null && name.trim() === entry.name)) {
                setName(picked.name);
              }
              setPicking(false);
            }}
          />,
          document.body,
        )}
    </Modal>
  );
}

export function NameDialog({
  title,
  initial,
  hint,
  taken,
  confirm,
  onSubmit,
  onClose,
}: {
  readonly title: string;
  readonly initial: string;
  readonly hint?: string;
  /** Names already in use (the item's own name is allowed). */
  readonly taken: readonly string[];
  readonly confirm: string;
  readonly onSubmit: (name: string) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t } = useAppState();
  const [name, setName] = useState(initial);
  const trimmed = name.trim();
  const problem =
    trimmed === ''
      ? t('libedit.dialogs.nameEmpty')
      : trimmed !== initial && taken.includes(trimmed)
        ? t('libedit.dialogs.nameTaken')
        : null;
  const submit = (): void => {
    if (problem === null) {
      onSubmit(trimmed);
    }
  };
  return (
    <Modal
      title={title}
      onClose={onClose}
      testId="libedit-name-dialog"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('tree.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={problem !== null}
            data-testid="libedit-name-confirm"
            onClick={submit}
          >
            {confirm}
          </button>
        </>
      }
    >
      {hint !== undefined && <p className="dialog__text dialog__text--muted">{hint}</p>}
      <label className="field">
        <span className="field__label">{t('libedit.dialogs.nameLabel')}</span>
        <input
          className="field__control"
          value={name}
          autoFocus
          spellCheck={false}
          aria-invalid={problem !== null}
          data-testid="libedit-name-input"
          onChange={(event) => {
            setName(event.target.value);
          }}
          onKeyDown={(event) => {
            if (event.key === 'Enter') {
              submit();
            }
          }}
        />
        {problem !== null && trimmed !== '' && <span className="field__error">{problem}</span>}
      </label>
    </Modal>
  );
}

export function DeleteDialog({
  name,
  usage,
  onConfirm,
  onClose,
}: {
  readonly name: string;
  readonly usage: Usage | null;
  readonly onConfirm: () => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t } = useAppState();
  const used = usage !== null && usage.placed + usage.board + usage.symbols + usage.components > 0;
  return (
    <Modal
      title={t('libedit.dialogs.deleteTitle', { name })}
      onClose={onClose}
      testId="libedit-delete-dialog"
      footer={
        <>
          <button type="button" className="button" onClick={onClose}>
            {t('tree.cancel')}
          </button>
          <button
            type="button"
            className="button button--danger"
            data-testid="libedit-delete-confirm"
            onClick={onConfirm}
          >
            {t('libedit.dialogs.delete')}
          </button>
        </>
      }
    >
      <p className="dialog__text">{t('libedit.dialogs.deleteText')}</p>
      {used && (
        <p className="callout callout--warning">{t('libedit.dialogs.deleteUsed', { ...usage })}</p>
      )}
    </Modal>
  );
}
