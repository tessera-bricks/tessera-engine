// Types of <tessera-viewer>. The element is registered by importing the package:
//   import '@tessera/viewer';
// The library (LDraw parts) is not in the package: point the `ldraw` attribute at a server that holds it.

export interface ProgressDetail { phase: 'wasm' | 'model' | 'library' | 'environment'; files?: number; requested?: number }
export interface ReadyDetail { backend: string; parts: number; steps: number; ms: number }
export interface ErrorDetail { message: string }
export interface PickDetail { part: PickedPart | null; x: number; y: number }
export interface TimeDetail { time: number; duration: number }

export interface PickedPart { id: number; part: string; color: number; step: number; distance: number; point: [number, number, number] }
export interface PartInfo { id: number; part: string; color: number; step: number }
export interface CameraState { target: [number, number, number]; distance: number; yaw: number; pitch: number; fov: number }
export interface ShotCamera {
  id: string; name: string; position: [number, number, number]; target: [number, number, number]; fov: number;
  space: string; dof: { focus: number; aperture: number } | null; locked: boolean;
}
export interface ViewerState {
  backend: string; parts: number; step: number; steps: number; time: number; duration: number;
  playing: boolean; look: string; clayColor: string;
}
export interface CaptureOptions { camera?: number; type?: 'image/png' | 'image/jpeg' | 'image/webp'; quality?: number }
export interface DownloadOptions extends CaptureOptions { filename?: string }
export interface FrameTimes { begin: number; end: number }

export type Look = 'color' | 'clay' | 'bfc' | 'facets';
export type Quality = 'quality' | 'balanced' | 'eco';
export type StereoMode = 'side-by-side' | 'crossed' | 'anaglyph' | 'off';

/** Attributes: src, ldraw, manifest, stage, timeline, autoplay, scene, loader, interactive, edges, conditional,
 * environment, look, clay-color, perf, pick, backend, quality. */
export class TesseraViewer extends HTMLElement {
  static observedAttributes: string[];
  readonly overlay: HTMLElement;
  /** The wasm viewer, once loaded: its methods are those of `pkg/tessera_web.d.ts`. */
  readonly viewer: any;

  whenReady(): Promise<this>;
  destroy(): void;
  onFrame(fn: (times: FrameTimes) => void): () => void;

  play(): Promise<void>;
  pause(): Promise<void>;
  seek(seconds: number): Promise<void>;
  setLoop(on: boolean): Promise<void>;
  loadTimeline(json: string | object): Promise<void>;
  loadScene(json: string | object): Promise<void>;
  loadArchive(source: string | ArrayBuffer | Uint8Array): Promise<void>;
  getTimeline(): Promise<any>;
  getStage(): Promise<any>;

  setStage(name: string): Promise<void>;
  stagePresets(): Promise<string[]>;
  /** Sets a parameter the current setting declares (`getStage().params`, by id); a colour is a number 0xRRGGBB. False when the setting has no such parameter. */
  setStageParam(id: string, value: number): Promise<boolean>;
  setEnvironment(url: string): Promise<void>;
  setSky(on: boolean): Promise<void>;
  setStep(step: number): Promise<void>;
  setEdges(on: boolean): Promise<void>;
  setConditional(on: boolean): Promise<void>;
  setLook(name: Look): Promise<void>;
  getLook(): Promise<Look>;
  setClayColor(color: string | number): Promise<void>;
  getClayColor(): Promise<string>;
  setQuality(name: Quality): Promise<void>;
  setStereo(mode: StereoMode, separation?: number): Promise<void>;
  setSplit(on: boolean): Promise<void>;
  explodeFromGround(): Promise<void>;

  getState(): Promise<ViewerState>;
  getParts(): Promise<PartInfo[]>;
  pick(clientX: number, clientY: number): Promise<PickedPart | null>;

  getCamera(): Promise<CameraState>;
  setCamera(camera: Partial<CameraState>): Promise<void>;
  reframe(): Promise<void>;
  shotCameras(): Promise<ShotCamera[]>;
  getShotCamera(index: number): Promise<ShotCamera>;
  addShotCamera(): Promise<number>;
  deleteShotCamera(index: number): Promise<void>;
  updateShotCamera(index: number, fields: Partial<ShotCamera>): Promise<void>;
  aimShotCamera(index: number): Promise<void>;
  lookThrough(index: number): Promise<void>;
  compositions(): Promise<{ id: string; name: string }[]>;
  lookComposition(id: string): Promise<void>;

  capture(options?: CaptureOptions): Promise<Blob>;
  download(options?: DownloadOptions): Promise<Blob>;

  setPerf(on: boolean): Promise<void>;
  getPerf(): Promise<{ fps: number; drawMs: number }>;

  addEventListener<K extends keyof TesseraViewerEventMap>(type: K, listener: (this: TesseraViewer, ev: TesseraViewerEventMap[K]) => any, options?: boolean | AddEventListenerOptions): void;
  addEventListener(type: string, listener: EventListenerOrEventListenerObject, options?: boolean | AddEventListenerOptions): void;
}

export interface TesseraViewerEventMap {
  'tessera-progress': CustomEvent<ProgressDetail>;
  'tessera-ready': CustomEvent<ReadyDetail>;
  'tessera-error': CustomEvent<ErrorDetail>;
  'tessera-pick': CustomEvent<PickDetail>;
  'tessera-time': CustomEvent<TimeDetail>;
}

declare global {
  interface HTMLElementTagNameMap { 'tessera-viewer': TesseraViewer }
}
