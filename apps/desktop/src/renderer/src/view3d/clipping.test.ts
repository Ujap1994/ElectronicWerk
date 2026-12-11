import { Box3, OrthographicCamera, PerspectiveCamera, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';

import { orthographicRange, perspectiveRange } from './clipping';

/** A 160 × 100 mm board with parts up to 20 mm high. */
const board = new Box3(new Vector3(0, 0, -0.05), new Vector3(160, 100, 1.65));
const part = new Box3(new Vector3(70, 40, 1.6), new Vector3(90, 60, 21.6));
const whole = board.clone().union(part);

function camera(at: [number, number, number], target: [number, number, number]): PerspectiveCamera {
  const c = new PerspectiveCamera(35, 1.5, 0.1, 10_000);
  c.up.set(0, 0, 1);
  c.position.set(...at);
  c.lookAt(new Vector3(...target));
  c.updateMatrixWorld();
  return c;
}

/** Smallest depth step a 24-bit buffer resolves at view depth `z`. */
function resolution(near: number, far: number, z: number): number {
  return (z * z * (far - near)) / (far * near * 2 ** 24);
}

describe('depth range of the 3D view', () => {
  it('keeps the layers of a whole board apart', () => {
    const c = camera([80, -150, 200], [80, 50, 0]);
    const { near, far } = perspectiveRange(c, whole, [board, part]);
    // Nothing is cut away.
    const farCorner = -new Vector3(160, 100, -0.05).applyMatrix4(c.matrixWorldInverse).z;
    expect(far).toBeGreaterThan(farCorner);
    expect(near).toBeLessThan(part.distanceToPoint(c.position));
    // The silkscreen lies 5 µm over the mask: far more than one depth step.
    expect(resolution(near, far, farCorner)).toBeLessThan(0.0005);
  });

  it('comes close to a part the camera nearly touches', () => {
    const c = camera([80, 30, 25], [80, 50, 10]);
    const { near } = perspectiveRange(c, whole, [board, part]);
    expect(near).toBeLessThan(part.distanceToPoint(c.position));
    expect(near).toBeGreaterThan(0);
  });

  it('works from below the board', () => {
    const c = camera([80, 50, -120], [80, 50, 0]);
    const { near, far } = perspectiveRange(c, whole, [board, part]);
    expect(near).toBeGreaterThan(80);
    expect(near).toBeLessThan(120);
    expect(far).toBeGreaterThan(141);
  });

  it('spans the scene in the orthographic view', () => {
    const c = new OrthographicCamera(-100, 100, 100, -100, -10_000, 10_000);
    c.up.set(0, 0, 1);
    c.position.set(80, 50, 300);
    c.lookAt(new Vector3(80, 50, 0));
    c.updateMatrixWorld();
    const { near, far } = orthographicRange(c, whole);
    expect(near).toBeLessThan(300 - 21.6);
    expect(far).toBeGreaterThan(300.05);
    expect(far - near).toBeLessThan(30);
  });

  it('falls back to a wide range without a scene', () => {
    const c = camera([0, 0, 10], [0, 0, 0]);
    expect(perspectiveRange(c, new Box3(), []).far).toBe(10_000);
  });
});
