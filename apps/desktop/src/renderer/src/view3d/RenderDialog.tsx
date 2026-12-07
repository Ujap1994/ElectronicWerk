/**
 * Render the 3D view as a picture: a size of its own, the background
 * (transparent for product pages and presentations), the quality (how many
 * passes are averaged) and the shadow under the board. The picture is
 * saved as a PNG file.
 */
import { useState, type ReactNode } from 'react';

import { Modal } from '../components/Modal';
import { CheckInput, SelectInput } from '../libedit/fields';
import { errorMessage } from '../project/labels';
import { useAppState } from '../state';
import type { RenderBackground } from './render';
import type { Board3dScene } from './scene3d';

type SizeKey = 'view' | 'hd' | 'qhd' | 'uhd' | 'square';
type Quality = 'draft' | 'good' | 'best';

const SIZES: Readonly<Record<Exclude<SizeKey, 'view'>, readonly [number, number]>> = {
  hd: [1920, 1080],
  qhd: [2560, 1440],
  uhd: [3840, 2160],
  square: [2048, 2048],
};

const SAMPLES: Readonly<Record<Quality, number>> = { draft: 8, good: 32, best: 128 };

const BACKGROUNDS: readonly RenderBackground[] = ['transparent', 'light', 'dark', 'white'];

/** The last choices, for the next render. */
let remembered: {
  size: SizeKey;
  background: RenderBackground;
  quality: Quality;
  shadow: boolean;
} = { size: 'hd', background: 'light', quality: 'good', shadow: true };

export function RenderDialog({
  scene,
  name,
  onSaved,
  onClose,
}: {
  readonly scene: Board3dScene;
  /** The board name, for the file name. */
  readonly name: string;
  readonly onSaved: (path: string) => void;
  readonly onClose: () => void;
}): ReactNode {
  const { t } = useAppState();
  const [size, setSize] = useState<SizeKey>(remembered.size);
  const [background, setBackground] = useState<RenderBackground>(remembered.background);
  const [quality, setQuality] = useState<Quality>(remembered.quality);
  const [shadow, setShadow] = useState(remembered.shadow);
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);

  const limit = scene.maxRenderSize();
  const view = scene.viewSize();
  const [wanted, high] = size === 'view' ? [view.width * 2, view.height * 2] : SIZES[size];
  const width = Math.min(limit, wanted);
  const height = Math.min(limit, high);

  const run = async (): Promise<void> => {
    remembered = { size, background, quality, shadow };
    setError(null);
    setProgress(0);
    try {
      const png = await scene.renderImage(
        {
          width,
          height,
          samples: SAMPLES[quality],
          background,
          shadow,
        },
        setProgress,
      );
      const path = await window.ew.dialogs.saveImage(`${name}-render.png`, png);
      if (path !== null) {
        onSaved(path);
        onClose();
      }
    } catch (reason) {
      setError(errorMessage(t, reason));
    } finally {
      setProgress(null);
    }
  };

  const busy = progress !== null;
  return (
    <Modal
      title={t('view3d.render.title')}
      onClose={onClose}
      testId="view3d-render-dialog"
      footer={
        <>
          <button type="button" className="button" disabled={busy} onClick={onClose}>
            {t('view3d.render.cancel')}
          </button>
          <button
            type="button"
            className="button button--primary"
            disabled={busy}
            data-testid="view3d-render-start"
            onClick={() => {
              void run();
            }}
          >
            {progress === null
              ? t('view3d.render.start')
              : t('view3d.render.running', { percent: Math.round(progress * 100) })}
          </button>
        </>
      }
    >
      <p className="field__hint">{t('view3d.render.hint')}</p>
      <div className="board-form board-form--grid">
        <SelectInput
          label={t('view3d.render.size')}
          value={size}
          testId="view3d-render-size"
          options={(['view', 'hd', 'qhd', 'uhd', 'square'] as const).map(
            (key) =>
              [
                key,
                key === 'view'
                  ? t('view3d.render.sizeView', {
                      width: Math.min(limit, view.width * 2),
                      height: Math.min(limit, view.height * 2),
                    })
                  : t(`view3d.render.sizes.${key}`),
              ] as const,
          )}
          onSave={setSize}
        />
        <SelectInput
          label={t('view3d.render.background')}
          value={background}
          testId="view3d-render-background"
          options={BACKGROUNDS.map((key) => [key, t(`view3d.render.backgrounds.${key}`)] as const)}
          onSave={setBackground}
        />
        <SelectInput
          label={t('view3d.render.quality')}
          value={quality}
          testId="view3d-render-quality"
          options={(['draft', 'good', 'best'] as const).map(
            (key) => [key, t(`view3d.render.qualities.${key}`)] as const,
          )}
          onSave={setQuality}
        />
        <CheckInput
          label={t('view3d.render.shadow')}
          checked={shadow}
          testId="view3d-render-shadow"
          onSave={setShadow}
        />
      </div>
      {busy && (
        <progress
          className="view3d__render-progress"
          max={1}
          value={progress}
          data-testid="view3d-render-progress"
        />
      )}
      {error !== null && (
        <p className="field__hint" role="alert">
          {error}
        </p>
      )}
    </Modal>
  );
}
