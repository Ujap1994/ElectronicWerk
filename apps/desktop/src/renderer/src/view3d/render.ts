/**
 * Renders of the 3D view: a picture in a size of its own, smoothed and lit
 * like a product photo. Many passes are averaged, each with the camera
 * moved by a fraction of a pixel (smooth edges) and the sun moved a little
 * (soft shadows); the board casts its shadow onto a floor that shows only
 * the shadow. The passes are kept in high dynamic range and mapped to the
 * picture at the end (ACES filmic, sRGB); the background can stay
 * transparent. The view on the screen does not change.
 */
import {
  type Box3,
  Color,
  DirectionalLight,
  HalfFloatType,
  LinearFilter,
  Mesh,
  NoBlending,
  type Object3D,
  OrthographicCamera,
  PCFShadowMap,
  type PerspectiveCamera,
  PlaneGeometry,
  RGBAFormat,
  type Scene,
  ShaderMaterial,
  ShadowMaterial,
  UnsignedByteType,
  Vector3,
  type WebGLRenderer,
  WebGLRenderTarget,
} from 'three';
import { FullScreenQuad } from 'three/addons/postprocessing/Pass.js';

/** The background of a render. */
export type RenderBackground = 'transparent' | 'light' | 'dark' | 'white';

export interface RenderOptions {
  /** Size in pixels. */
  readonly width: number;
  readonly height: number;
  /** Passes to average (more: smoother edges and shadows). */
  readonly samples: number;
  readonly background: RenderBackground;
  /** A shadow on the floor under the board. */
  readonly shadow: boolean;
}

const BACKGROUNDS: Readonly<Record<Exclude<RenderBackground, 'transparent'>, number>> = {
  light: 0xdfe3e8,
  dark: 0x1d2127,
  white: 0xffffff,
};

/** A linear colour channel (three.js keeps colours linear) as sRGB. */
function srgbOf(linear: number): number {
  return linear <= 0.0031308 ? linear * 12.92 : 1.055 * linear ** (1 / 2.4) - 0.055;
}

/** Low-discrepancy offsets in [0, 1) (Halton sequence). */
export function halton(index: number, base: number): number {
  let result = 0;
  let fraction = 1 / base;
  let i = index + 1;
  while (i > 0) {
    result += fraction * (i % base);
    i = Math.floor(i / base);
    fraction /= base;
  }
  return result;
}

/** Averages a pass into the running mean: mean·(1−w) + pass·w. */
function blendMaterial(): ShaderMaterial {
  return new ShaderMaterial({
    uniforms: {
      mean: { value: null },
      pass: { value: null },
      weight: { value: 1 },
    },
    vertexShader: /* glsl */ `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }`,
    fragmentShader: /* glsl */ `
      uniform sampler2D mean;
      uniform sampler2D pass;
      uniform float weight;
      varying vec2 vUv;
      void main() {
        gl_FragColor = mix(texture2D(mean, vUv), texture2D(pass, vUv), weight);
      }`,
    blending: NoBlending,
    depthTest: false,
    depthWrite: false,
  });
}

/**
 * Maps the averaged light to the picture: ACES filmic, sRGB, then over the
 * background (sRGB, alpha 0: stays transparent, straight alpha).
 */
function outputMaterial(
  exposure: number,
  background: [number, number, number, number],
): ShaderMaterial {
  return new ShaderMaterial({
    uniforms: {
      mean: { value: null },
      exposure: { value: exposure },
      background: { value: background },
    },
    vertexShader: /* glsl */ `
      varying vec2 vUv;
      void main() {
        vUv = uv;
        gl_Position = vec4(position.xy, 0.0, 1.0);
      }`,
    fragmentShader: /* glsl */ `
      uniform sampler2D mean;
      uniform float exposure;
      uniform vec4 background;
      varying vec2 vUv;
      vec3 aces(vec3 x) {
        // Narkowicz's fit of the ACES filmic curve.
        return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
      }
      vec3 srgb(vec3 c) {
        return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
      }
      void main() {
        vec4 c = texture2D(mean, vUv);
        // The passes are premultiplied by their coverage.
        vec3 color = c.a > 0.0 ? c.rgb / c.a : vec3(0.0);
        vec3 shown = srgb(aces(color * exposure));
        gl_FragColor = background.a > 0.0
          ? vec4(mix(background.rgb, shown, c.a), 1.0)
          : vec4(shown, c.a);
      }`,
    blending: NoBlending,
    depthTest: false,
    depthWrite: false,
  });
}

/** What a render needs from the scene of the 3D view. */
export interface RenderContext {
  readonly renderer: WebGLRenderer;
  readonly scene: Scene;
  readonly camera: PerspectiveCamera | OrthographicCamera;
  /** The objects that cast and receive shadows. */
  readonly solids: readonly Object3D[];
  /** The box of the board and its parts. */
  readonly bounds: Box3;
  /** The light of the view, dimmed while the render sun shines. */
  readonly sun: DirectionalLight;
  /** Sets the camera to an aspect ratio (and back). */
  readonly setAspect: (aspect: number) => void;
}

const nextFrame = (): Promise<void> =>
  new Promise((resolve) => {
    requestAnimationFrame(() => {
      resolve();
    });
  });

/**
 * Renders the scene as RGBA pixels (top row first, straight alpha).
 * `onProgress` gets the share of passes done.
 */
export async function renderPixels(
  context: RenderContext,
  options: RenderOptions,
  onProgress: (done: number) => void = () => undefined,
): Promise<Uint8ClampedArray> {
  const { renderer, scene, camera, bounds } = context;
  const limit = Math.min(renderer.capabilities.maxTextureSize, 8192);
  const width = Math.max(16, Math.min(limit, Math.round(options.width)));
  const height = Math.max(16, Math.min(limit, Math.round(options.height)));
  const samples = Math.max(1, Math.round(options.samples));

  // What the render changes, to put it back.
  const before = {
    background: scene.background,
    shadows: renderer.shadowMap.enabled,
    shadowType: renderer.shadowMap.type,
    clear: renderer.getClearColor(new Color()),
    clearAlpha: renderer.getClearAlpha(),
    sun: context.sun.intensity,
    target: renderer.getRenderTarget(),
  };
  const flags: [Object3D, boolean, boolean][] = [];
  for (const root of context.solids) {
    root.traverse((node: Object3D) => {
      if (node instanceof Mesh) {
        flags.push([node as Object3D, node.castShadow, node.receiveShadow]);
        node.castShadow = true;
        node.receiveShadow = true;
      }
    });
  }

  // The sun of the render: from the front left, high, with a shadow.
  const center = bounds.getCenter(new Vector3());
  const size = Math.max(bounds.getSize(new Vector3()).length(), 1);
  const sun = new DirectionalLight(0xffffff, 2.2);
  const toSun = new Vector3(-0.35, -0.55, 1).normalize();
  sun.target.position.copy(center);
  sun.castShadow = options.shadow;
  sun.shadow.mapSize.set(4096, 4096);
  const shadowCamera = sun.shadow.camera;
  if (shadowCamera instanceof OrthographicCamera) {
    shadowCamera.left = -size;
    shadowCamera.right = size;
    shadowCamera.top = size;
    shadowCamera.bottom = -size;
    shadowCamera.near = 0.01 * size;
    shadowCamera.far = 4 * size;
    shadowCamera.updateProjectionMatrix();
  }
  sun.shadow.bias = -0.0004;
  sun.shadow.normalBias = 0.0015 * size;
  sun.shadow.radius = 2;
  scene.add(sun, sun.target);
  context.sun.intensity = before.sun * 0.35;

  // A floor that shows only the shadow, just under the board.
  const floorMaterial = new ShadowMaterial({
    opacity: options.background === 'dark' ? 0.55 : 0.28,
  });
  const floor = new Mesh(new PlaneGeometry(size * 8, size * 8), floorMaterial);
  floor.position.set(center.x, center.y, bounds.min.z - 0.002 * size);
  floor.receiveShadow = true;
  floor.visible = options.shadow;
  scene.add(floor);

  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = PCFShadowMap;
  renderer.shadowMap.needsUpdate = true;
  // The passes keep the coverage in alpha; the background comes last.
  scene.background = null;
  renderer.setClearColor(0x000000, 0);
  const back =
    options.background === 'transparent' ? null : new Color(BACKGROUNDS[options.background]);

  const settings = {
    type: HalfFloatType,
    format: RGBAFormat,
    minFilter: LinearFilter,
    magFilter: LinearFilter,
    depthBuffer: false,
  } as const;
  const pass = new WebGLRenderTarget(width, height, { type: HalfFloatType, samples: 4 });
  let mean = new WebGLRenderTarget(width, height, settings);
  let next = new WebGLRenderTarget(width, height, settings);
  const output = new WebGLRenderTarget(width, height, {
    type: UnsignedByteType,
    format: RGBAFormat,
    depthBuffer: false,
  });
  const blend = blendMaterial();
  const finish = outputMaterial(
    1,
    back === null ? [0, 0, 0, 0] : [srgbOf(back.r), srgbOf(back.g), srgbOf(back.b), 1],
  );
  const quad = new FullScreenQuad(blend);
  context.setAspect(width / height);
  try {
    for (let i = 0; i < samples; i += 1) {
      // Smooth edges: the camera a fraction of a pixel aside.
      const jx = samples === 1 ? 0 : halton(i, 2) - 0.5;
      const jy = samples === 1 ? 0 : halton(i, 3) - 0.5;
      camera.setViewOffset(width, height, jx, jy, width, height);
      // Soft shadows: the sun anywhere in a small disc (about 3°).
      const angle = 2 * Math.PI * halton(i, 5);
      const radius = samples === 1 ? 0 : 0.055 * Math.sqrt(halton(i, 7));
      const offset = new Vector3(Math.cos(angle), Math.sin(angle), 0).multiplyScalar(radius);
      sun.position.copy(center).addScaledVector(toSun.clone().add(offset).normalize(), 2 * size);
      sun.shadow.needsUpdate = true;
      renderer.setRenderTarget(pass);
      renderer.clear();
      renderer.render(scene, camera);
      blend.uniforms['mean'] = { value: mean.texture };
      blend.uniforms['pass'] = { value: pass.texture };
      blend.uniforms['weight'] = { value: 1 / (i + 1) };
      renderer.setRenderTarget(next);
      quad.render(renderer);
      [mean, next] = [next, mean];
      if (i % 4 === 3) {
        onProgress((i + 1) / samples);
        await nextFrame();
      }
    }
    quad.material = finish;
    finish.uniforms['mean'] = { value: mean.texture };
    renderer.setRenderTarget(output);
    quad.render(renderer);
    const raw = new Uint8Array(width * height * 4);
    renderer.readRenderTargetPixels(output, 0, 0, width, height, raw);
    // The render target's rows run from the bottom.
    const pixels = new Uint8ClampedArray(width * height * 4);
    const row = width * 4;
    for (let y = 0; y < height; y += 1) {
      pixels.set(raw.subarray((height - 1 - y) * row, (height - y) * row), y * row);
    }
    onProgress(1);
    return pixels;
  } finally {
    camera.clearViewOffset();
    context.setAspect(0);
    renderer.setRenderTarget(before.target);
    renderer.shadowMap.enabled = before.shadows;
    renderer.shadowMap.type = before.shadowType;
    renderer.setClearColor(before.clear, before.clearAlpha);
    scene.background = before.background;
    context.sun.intensity = before.sun;
    scene.remove(sun, sun.target, floor);
    sun.dispose();
    floor.geometry.dispose();
    floorMaterial.dispose();
    for (const [mesh, cast, receive] of flags) {
      mesh.castShadow = cast;
      mesh.receiveShadow = receive;
    }
    for (const target of [pass, mean, next, output]) {
      target.dispose();
    }
    blend.dispose();
    finish.dispose();
    quad.dispose();
  }
}

/** RGBA pixels (top row first) as a PNG file. */
export async function pixelsToPng(
  pixels: Uint8ClampedArray,
  width: number,
  height: number,
): Promise<Uint8Array> {
  const canvas = new OffscreenCanvas(width, height);
  const context = canvas.getContext('2d');
  if (context === null) {
    throw new Error('no 2D canvas');
  }
  context.putImageData(new ImageData(new Uint8ClampedArray(pixels), width, height), 0, 0);
  const blob = await canvas.convertToBlob({ type: 'image/png' });
  return new Uint8Array(await blob.arrayBuffer());
}
