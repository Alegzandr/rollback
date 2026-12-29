// What travels between the engine, the main process and the page. Mirrors services/src.

export interface Clip {
  id: number;
  /** Executable of the game, without its extension. "Desktop" when there was none. */
  app: string;
  /** Unix milliseconds. */
  takenAt: number;
  /** Seconds. */
  duration: number;
  width: number;
  height: number;
  /** Bytes, exports included. */
  size: number;
  favorite: boolean;
  /** What the user kept of it: its start and its end, in seconds. */
  moment: [number, number] | null;
  /** Its disk is not there. */
  missing: boolean;
  /** The file of its picture. `poster` instead of `thumbnail` gives the large one. */
  thumbnail: string | null;
}

/** `moment` is what the user keeps, cut without a new encoding. The others are exports. */
export const DESTINATIONS = ['moment', 'discord', 'youtube', 'x', 'vertical'] as const;
export type Destination = (typeof DESTINATIONS)[number];

export interface Frame {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface ExportRequest {
  clipId: number;
  destination: Destination;
  start: number;
  end: number;
  pcVolume: number;
  micVolume: number;
  stretch: boolean;
  frame: Frame | null;
}

export interface ExportPlan {
  width: number;
  height: number;
  fps: number;
  size: number;
  maxLength: number | null;
  tooLong: boolean;
}

export interface Export {
  id: number;
  clipId: number;
  destination: Destination;
  state: 'waiting' | 'running' | 'done' | 'failed' | 'cancelled';
  progress: number;
  path: string | null;
  size: number;
  code: string | null;
}

export interface Status {
  measured: boolean;
  neededBytes: number;
  maxBytes: number;
  maxSeconds: number;
  clipBytes: number;
  screenWidth: number;
  screenHeight: number;
  screenHz: number;
  fps: number;
  autoFps: number;
  codec: string;
  shortcut: boolean;
  paused: boolean;
}

export interface Settings {
  shortcut: string;
  clipSeconds: number;
  resolution: number | null;
  fps: number | null;
  folder: string | null;
  maxSpace: number | null;
  /** Identifiers of Windows. */
  soundDevice: string | null;
  microphoneDevice: string | null;
}

export type SettingChange = { [K in Exclude<keyof Settings, 'folder'>]: { key: K; value: Settings[K] } }[Exclude<
  keyof Settings,
  'folder'
>];

export interface Snapshot {
  clips: Clip[];
  space: {
    used: number;
    favorites: number;
    limit: number;
    free: number;
    disk: number;
    low: boolean;
    paused: boolean;
    excess: number;
    excessClips: number;
    recycleFailed: boolean;
  };
  folder: { path: string; default: string; missing: boolean };
  settings: Settings;
  status: Status;
  engineMemory: number;
  problem: 'diskFull' | 'notSaved' | null;
  /** The game that hid from the last clip. */
  hiddenGame: string | null;
  move: { clips: number; done: number; failed: number; over: boolean; stopped: boolean } | null;
  exports: Export[];
  memory: Partial<Memory> | null;
}

/** Of the strip of pictures of a clip, as in services/src/preview.rs. */
export const STRIP_PICTURES = 12;
export const CURVE = 8;

export interface ClipDetails {
  duration: number;
  width: number;
  height: number;
  fps: number;
  audioTracks: number;
  /** Seconds. */
  keyFrames: number[];
  /** The pictures and the waves of the timeline exist. */
  ready: boolean;
  curve: number;
  stripPictures: number;
  wavesPerSecond: number;
}

export interface FolderQuestion {
  folder: string;
  clips: number;
  size: number;
  missingSpace: number;
}

export interface SoundDevice {
  id: string;
  name: string;
  /** The one of Windows. */
  isDefault: boolean;
}

/** Only what is plugged now. */
export interface SoundDevices {
  outputs: SoundDevice[];
  microphones: SoundDevice[];
}

/** What the user finds again when the window comes back. */
export interface Memory {
  screen: 'gallery' | 'settings';
  view: 'timeline' | 'list';
  favorites: boolean;
  /** The only game shown, `null` for all of them. */
  game: string | null;
  /** The clip selected in the list. */
  selected: number | null;
  /** How far each view is scrolled. */
  scroll: number;
  /** The clip open in the re-cut screen. */
  open: { id: number; start: number; end: number; position: number } | null;
  destination: Destination;
  pcVolume: number;
  micVolume: number;
  /** Sizes of clips, such as "1920x1200", that the user does not want stretched. */
  unstretched: string[];
  /** The last vertical framing for each size of clip. */
  frames: Record<string, Frame>;
}

/** Every call the page can make to the engine: parameters, then result. */
export interface Calls {
  snapshot: [undefined, Snapshot];
  remember: [Memory, null];
  refresh: [undefined, null];
  'clip.open': [{ id: number }, ClipDetails];
  'clip.close': [undefined, null];
  'clip.favorite': [{ id: number; favorite: boolean }, null];
  'export.plan': [ExportRequest, ExportPlan];
  'export.start': [ExportRequest, number];
  'export.cancel': [number, null];
  'settings.set': [SettingChange, null];
  'sound.devices': [undefined, SoundDevices];
  'folder.change': [{ path: string; moveClips?: boolean }, FolderQuestion | null];
  'move.stop': [undefined, null];
  'move.acknowledge': [undefined, null];
  'cleanup.run': [undefined, null];
}

export interface Events {
  changed: null;
  exports: Export[];
  status: Status;
  /** The pictures and the waves of this clip exist. */
  preview: number;
  /** The engine answers, or no longer does. */
  connected: boolean;
}

export type Answer = { result: unknown } | { error: { code: string; message: string } };

/** What the preload script gives to the page. */
export interface Bridge {
  language: 'en' | 'fr';
  /** For dates and numbers: the user's own variant of the language. */
  locale: string;
  call(method: string, params: unknown): Promise<Answer>;
  on(listener: (event: string, data: unknown) => void): void;
  /** The gallery is drawn: the window can be shown. */
  ready(): void;
  remember(memory: Memory): void;
  /** Shows a clip, or the file of a finished export, in Windows Explorer. */
  showClip(id: number): void;
  showExport(id: number): void;
  /** Opens the folder of the clips. */
  showFolder(): void;
  pickFolder(current: string): Promise<string | null>;
  startEngine(): void;
}
