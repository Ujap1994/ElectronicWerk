/**
 * The depth range of the 3D view's cameras.
 *
 * The board's layers lie a few micrometres apart: the solder mask 10 µm
 * over the copper, the silkscreen 5 µm over the mask. A depth buffer has
 * 24 bits, and a perspective camera spends most of them close to its near
 * plane: with the near plane far in front of the board, the layers end up
 * on the same depth values and show through each other in flickering
 * triangles while the view turns. So the near plane moves up to the
 * nearest object and the far plane back to the farthest corner before
 * every frame.
 */
import {
  Matrix4,
  Vector3,
  type Box3,
  type OrthographicCamera,
  type PerspectiveCamera,
} from 'three';

export interface DepthRange {
  readonly near: number;
  readonly far: number;
}

const corner = new Vector3();
const toView = new Matrix4();

/** Nearest and farthest view depth of a box's corners (in front: > 0). */
function depths(box: Box3, view: Matrix4): [number, number] {
  let min = Infinity;
  let max = -Infinity;
  for (let i = 0; i < 8; i += 1) {
    corner
      .set(
        i & 1 ? box.max.x : box.min.x,
        i & 2 ? box.max.y : box.min.y,
        i & 4 ? box.max.z : box.min.z,
      )
      .applyMatrix4(view);
    min = Math.min(min, -corner.z);
    max = Math.max(max, -corner.z);
  }
  return [min, max];
}

/**
 * A perspective camera's range: up to the farthest corner of `whole`, and
 * from just in front of the nearest of `boxes` (the board and each part).
 * A point inside the view lies at most at the angle of the view's corners
 * from its axis, so its depth is at least its distance times that angle's
 * cosine.
 */
export function perspectiveRange(
  camera: PerspectiveCamera,
  whole: Box3,
  boxes: readonly Box3[],
): DepthRange {
  if (whole.isEmpty()) {
    return { near: 0.1, far: 10_000 };
  }
  camera.updateMatrixWorld();
  toView.copy(camera.matrixWorld).invert();
  const [, farthest] = depths(whole, toView);
  if (farthest <= 0) {
    return { near: 0.1, far: 10_000 };
  }
  const far = farthest * 1.02 + 1;
  const tanV = Math.tan((camera.fov * Math.PI) / 360) / Math.max(camera.zoom, 1e-6);
  const tanD = tanV * Math.hypot(1, camera.aspect);
  const cosMax = 1 / Math.hypot(1, tanD);
  let nearest = Infinity;
  for (const box of boxes) {
    if (!box.isEmpty()) {
      nearest = Math.min(nearest, box.distanceToPoint(camera.position));
    }
  }
  if (!Number.isFinite(nearest)) {
    nearest = whole.distanceToPoint(camera.position);
  }
  const near = Math.max(nearest * cosMax * 0.9, far * 1e-5, 1e-3);
  return { near: Math.min(near, far * 0.9), far };
}

/** An orthographic camera's range: just around the whole scene. */
export function orthographicRange(camera: OrthographicCamera, whole: Box3): DepthRange {
  if (whole.isEmpty()) {
    return { near: -10_000, far: 10_000 };
  }
  camera.updateMatrixWorld();
  toView.copy(camera.matrixWorld).invert();
  const [min, max] = depths(whole, toView);
  const margin = (max - min) * 0.02 + 0.5;
  return { near: min - margin, far: max + margin };
}
