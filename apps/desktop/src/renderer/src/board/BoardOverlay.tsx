import { useEffect, useRef, useState, useSyncExternalStore, type ReactNode } from 'react';

import { formatLength, type Units } from '@shared/project';

import { useAppState } from '../state';
import type { ViewerController } from '../viewer/controller';
import type { BoardEditor, BoardSnapshot, Point } from './editor';
import { offsetOf, previewOf } from './dimension';
import { drcState } from './stores';

function layerClass(layer: string): string {
  if (layer === 'cu.top') {
    return 'board-preview--top';
  }
  if (layer === 'cu.bottom') {
    return 'board-preview--bottom';
  }
  return 'board-preview--inner';
}

function TextPrompt({
  editor,
  state,
  at,
}: {
  readonly editor: BoardEditor;
  readonly state: BoardSnapshot;
  readonly at: Point;
}): ReactNode {
  const { t } = useAppState();
  const [value, setValue] = useState(state.prompt?.value ?? '');
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    ref.current?.focus();
  }, []);
  return (
    <form
      className="prompt"
      style={{ left: at[0] + 12, top: at[1] + 12 }}
      data-testid="board-prompt"
      onSubmit={(event) => {
        event.preventDefault();
        editor.submitPrompt(value);
      }}
    >
      <label className="prompt__label" htmlFor="board-prompt-input">
        {t('board.prompts.text')}
      </label>
      <input
        ref={ref}
        id="board-prompt-input"
        className="prompt__input"
        value={value}
        spellCheck={false}
        data-testid="board-prompt-input"
        onChange={(event) => {
          setValue(event.target.value);
        }}
        onKeyDown={(event) => {
          if (event.key === 'Escape') {
            event.preventDefault();
            editor.cancelPrompt();
          }
        }}
      />
    </form>
  );
}

/** Previews of the layout editor, the ratsnest and DRC markers over the canvas. */
export function BoardOverlay({
  controller,
  editor,
  doc,
  units,
}: {
  readonly controller: ViewerController;
  readonly editor: BoardEditor;
  readonly doc: string;
  readonly units: Units;
}): ReactNode {
  const state = useSyncExternalStore(editor.subscribe, editor.snapshot);
  const { snapshot } = useAppState();
  const view = useSyncExternalStore(controller.subscribeView, controller.view);
  const drc = useSyncExternalStore(drcState.subscribe, drcState.get);
  const scale = view.scale;
  const screen = (p: Point): Point => controller.screenOf(p);
  const line = (points: readonly Point[]): string =>
    points.map((p) => screen(p).join(',')).join(' ');
  const elements: ReactNode[] = [];
  const report = drc.doc === doc ? drc.report : null;

  // Ratsnest.
  if (drc.ratsnest && report !== null) {
    report.airwires.forEach((wire, index) => {
      const [x1, y1] = screen(wire.from);
      const [x2, y2] = screen(wire.to);
      elements.push(
        <line
          key={`air-${index.toString()}`}
          className="board-airwire"
          x1={x1}
          y1={y1}
          x2={x2}
          y2={y2}
        />,
      );
    });
  }

  // DRC markers.
  if (drc.open && report !== null) {
    for (const finding of report.findings) {
      if (finding.excluded || finding.code === 'unrouted') {
        continue;
      }
      const [x, y] = screen(finding.at);
      elements.push(
        <g key={`drc-${finding.key}`} className="board-marker" data-severity={finding.severity}>
          <circle className="board-marker__halo" cx={x} cy={y} r={9} />
          <circle className="board-marker__ring" cx={x} cy={y} r={9} />
          <line className="board-marker__mark" x1={x} y1={y - 4} x2={x} y2={y + 1} />
          <circle className="board-marker__dot" cx={x} cy={y + 4} r={1.2} />
        </g>,
      );
    }
  }

  // Alignment guides of a move: the line a part snapped to.
  const guides = state.move?.guides;
  if (guides !== undefined && guides.x !== null) {
    const [gx] = screen([guides.x, 0]);
    elements.push(
      <line
        key="guide-x"
        className="board-align-guide"
        x1={gx}
        y1={0}
        x2={gx}
        y2={20_000}
        data-testid="align-guide-x"
      />,
    );
  }
  if (guides !== undefined && guides.y !== null) {
    const [, gy] = screen([0, guides.y]);
    elements.push(
      <line
        key="guide-y"
        className="board-align-guide"
        x1={0}
        y1={gy}
        x2={20_000}
        y2={gy}
        data-testid="align-guide-y"
      />,
    );
  }

  // Tracks an edit in progress would leave (a dragged track and its
  // neighbours).
  state.preview?.forEach((track, index) => {
    elements.push(
      <polyline
        key={`preview-${index.toString()}`}
        className={`board-preview ${layerClass(track.layer)}`}
        strokeWidth={Math.max(1, track.width * scale)}
        points={line([track.start, track.end])}
        data-testid="edit-preview"
      />,
    );
  });

  // The route being drawn.
  const route = state.route;
  if (route !== null) {
    // With arc corners the rounded paths replace the fixed segments they
    // cover: the frozen ones on layers left behind and the live chain.
    const live = route.drawn === null ? route.fixed.length : route.fixed.length - route.drawnLead;
    const covered = (index: number): boolean =>
      index >= live || route.frozen.some((path) => index >= path.from && index < path.to);
    route.fixed.forEach((segment, index) => {
      if (covered(index)) {
        return;
      }
      elements.push(
        <polyline
          key={`fixed-${index.toString()}`}
          className={`board-preview ${layerClass(segment.layer)}`}
          strokeWidth={Math.max(1, segment.width * scale)}
          points={line(segment.points)}
        />,
      );
    });
    route.frozen.forEach((path, index) => {
      elements.push(
        <polyline
          key={`frozen-${index.toString()}`}
          className={`board-preview ${layerClass(path.layer)}`}
          strokeWidth={Math.max(1, path.width * scale)}
          points={line(path.points)}
          data-testid="route-arcs-frozen"
        />,
      );
    });
    const shown = route.drawn ?? route.preview;
    if (shown.length >= 2) {
      elements.push(
        <polyline
          key="live"
          className={`board-preview board-preview--live ${layerClass(route.layer)}`}
          data-reached={route.reached}
          data-arcs={route.drawn !== null}
          strokeWidth={Math.max(1, route.width * scale)}
          points={line(shown)}
          data-testid="route-preview"
        />,
      );
    }
    // The other track of a differential pair.
    if (route.pair !== null && route.pair.preview.length >= 2) {
      elements.push(
        <polyline
          key="pair"
          className={`board-preview board-preview--live ${layerClass(route.layer)}`}
          data-reached={route.reached}
          strokeWidth={Math.max(1, route.width * scale)}
          points={line(route.pair.preview)}
          data-testid="pair-preview"
        />,
      );
    }
    for (const [index, via] of route.vias.entries()) {
      const [x, y] = screen(via.at);
      elements.push(
        <circle
          key={`via-${index.toString()}`}
          className="board-preview-via"
          data-micro={via.micro}
          cx={x}
          cy={y}
          r={Math.max(2, (via.diameter * scale) / 2)}
        />,
      );
    }
    const end = route.preview.at(-1);
    if (end !== undefined) {
      const [x, y] = screen(end);
      elements.push(
        <circle
          key="via-ghost"
          className="board-preview-via board-preview-via--ghost"
          data-fits={route.viaFits}
          cx={x}
          cy={y}
          r={Math.max(2, (route.viaDiameter * scale) / 2)}
        />,
      );
    }
  }

  // A bus: its collected starts and every track of the live preview.
  const bus = state.bus;
  if (bus !== null) {
    bus.previews.forEach((points, index) => {
      if (points.length >= 2) {
        elements.push(
          <polyline
            key={`bus-${index.toString()}`}
            className={`board-preview board-preview--live ${layerClass(bus.layer)}`}
            data-reached={bus.reached}
            data-landed={bus.landed}
            strokeWidth={Math.max(1, bus.width * scale)}
            points={line(points)}
            data-testid="bus-preview"
          />,
        );
      }
    });
    bus.members.forEach((member, index) => {
      const [x, y] = screen(member.start);
      elements.push(
        <circle
          key={`bus-start-${index.toString()}`}
          className="board-bus-start"
          cx={x}
          cy={y}
          r={6}
          data-testid="bus-start"
        />,
      );
    });
  }

  // A dimension being placed: its lines so far and the measured value.
  const cursor = state.cursor;
  const [first, second] = state.polygon;
  if (state.tool === 'dimension' && first !== undefined) {
    const kind = state.dimension;
    const end = second ?? cursor;
    if (end !== null) {
      const offset =
        second !== undefined && cursor !== null && kind !== 'leader'
          ? offsetOf(kind, first, second, cursor)
          : 0;
      const preview = previewOf(kind, first, end, offset);
      preview.lines.forEach(([a, b], index) => {
        const [x1, y1] = screen(a);
        const [x2, y2] = screen(b);
        elements.push(
          <line
            key={`dim-${index.toString()}`}
            className="board-dimension"
            x1={x1}
            y1={y1}
            x2={x2}
            y2={y2}
          />,
        );
      });
      if (kind !== 'leader') {
        const [x, y] = screen(preview.at);
        elements.push(
          <text
            key="dim-value"
            className="board-dimension__value"
            x={x}
            y={y - 6}
            data-testid="dimension-preview"
          >
            {formatLength(Math.round(preview.value), units, snapshot.language)}
          </text>,
        );
      }
    }
  } else if (state.polygon.length > 0) {
    const first = state.polygon[0];
    if (
      (state.tool === 'outline' || state.tool === 'room') &&
      state.outlineShape === 'rect' &&
      state.polygon.length === 1 &&
      first !== undefined &&
      cursor !== null
    ) {
      const [x0, y0] = screen(first);
      const [x1, y1] = screen(cursor);
      elements.push(
        <rect
          key="outline-rect"
          className={`board-polygon board-polygon--${state.tool}`}
          x={Math.min(x0, x1)}
          y={Math.min(y0, y1)}
          width={Math.abs(x1 - x0)}
          height={Math.abs(y1 - y0)}
        />,
      );
    } else {
      const points = cursor === null ? state.polygon : [...state.polygon, cursor];
      elements.push(
        <polygon
          key="polygon"
          className={`board-polygon board-polygon--${state.tool}`}
          points={line(points)}
          data-testid="polygon-preview"
        />,
      );
    }
  }

  // The place of a new footprint.
  if (state.tool === 'footprint' && cursor !== null) {
    const [x, y] = screen(cursor);
    elements.push(
      <g key="ghost" className="board-ghost">
        <line x1={x - 10} y1={y} x2={x + 10} y2={y} />
        <line x1={x} y1={y - 10} x2={x} y2={y + 10} />
        <circle cx={x} cy={y} r={14} />
      </g>,
    );
  }

  const prompt = state.prompt;
  return (
    <>
      {elements.length > 0 && (
        <svg
          className="viewer__overlay board-overlay"
          aria-hidden="true"
          data-testid="board-overlay"
        >
          {elements}
        </svg>
      )}
      {prompt !== null && <TextPrompt editor={editor} state={state} at={screen(prompt.at)} />}
    </>
  );
}
