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
  /** Bytes. */
  size: number;
  favorite: boolean;
  /** What is left is the moment that the user kept. */
  adjusted: boolean;
  /** Its disk is not there. */
  missing: boolean;
  thumbnail: boolean;
  /** The folder of its previews. */
  preview: string;
}

/** The part of a clip that the user selected. */
export interface Moment {
  clipId: number;
  start: number;
  end: number;
  stretch: boolean;
}

/** Where an export is meant to be posted. */
export const DESTINATIONS = ['discord', 'youtube', 'vertical', 'x'] as const;
export type Destination = (typeof DESTINATIONS)[number];

/** Seconds, as in services/src/exports.rs. */
export const MAX_LENGTH: Partial<Record<Destination, number>> = { discord: 600, vertical: 180, x: 140 };

/** The last export, one at a time. */
export interface Export {
  clipId: number;
  destination: Destination;
  state: 'running' | 'done' | 'failed' | 'cancelled';
  /** From 0 to 1. */
  progress: number;
  /** Bytes, once it is done. */
  size: number;
  /** Why it failed. */
  code: string | null;
  /** Over while the window was closed. */
  unseen: boolean;
}

export interface Status {
  measured: boolean;
  /** The most that the buffer may take with the current settings, then in memory and on the disk. */
  maxBytes: number;
  memoryBytes: number;
  diskBytes: number;
  /** The settings ask for the disk, which is too full or too slow. */
  diskRefused: boolean;
  /** Bytes per second with the current settings, on average and in busy scenes. */
  clipRate: number;
  busyRate: number;
  screenWidth: number;
  screenHeight: number;
  /** Frames per second that the screen and the encoder allow. */
  maxFps: number;
  fps: number;
  codec: string;
  shortcut: boolean;
  paused: boolean;
}

export interface Settings {
  shortcut: string;
  clipSeconds: number;
  resolution: number | null;
  fps: number;
  folder: string | null;
  maxSpace: number | null;
  /** Identifiers of Windows. */
  soundDevice: string | null;
  microphoneDevice: string | null;
  /** Of Rollback's own sounds, from 0 to 100. */
  alertVolume: number;
  /** The last minutes wait on the disk instead of in memory. */
  bufferOnDisk: boolean;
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
  /** `null` until the first one. */
  export: Export | null;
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
  /** Sizes of clips, such as "1920x1200", that the user does not want stretched. */
  unstretched: string[];
}

/** Every call the page can make to the engine: parameters, then result. */
export interface Calls {
  snapshot: [undefined, Snapshot];
  remember: [Memory, null];
  refresh: [undefined, null];
  'clip.open': [{ id: number }, ClipDetails];
  'clip.close': [undefined, null];
  'clip.favorite': [{ id: number; favorite: boolean }, null];
  /** Hides them. Their files wait for `clips.settle`, or for the window to close. */
  'clips.delete': [{ ids: number[] }, null];
  /** Brings them back, until they are settled. */
  'clips.restore': [{ ids: number[] }, null];
  'clips.settle': [{ ids: number[] }, null];
  /** Replaces the recording. Returns the size of the clip. */
  'moment.keep': [Moment, number];
  /** Returns once it has started. */
  'export.start': [{ clipId: number; destination: Destination; stretch: boolean }, null];
  'export.cancel': [undefined, null];
  'export.seen': [undefined, null];
  'settings.set': [SettingChange, null];
  'sound.devices': [undefined, SoundDevices];
  /** Plays the sound of a saved clip at this volume. */
  'alert.preview': [number, null];
  /** Whether the engine starts with Windows. */
  'startup.get': [undefined, boolean];
  'startup.set': [boolean, boolean];
  'folder.change': [{ path: string; moveClips?: boolean }, FolderQuestion | null];
  'move.stop': [undefined, null];
  'move.acknowledge': [undefined, null];
  'cleanup.run': [undefined, null];
}

export interface Events {
  changed: null;
  status: Status;
  export: Export;
  /** The pictures and the waves of this clip exist. */
  preview: number;
  /** The engine answers, or no longer does. */
  connected: boolean;
  /** The window is on the screen. */
  shown: null;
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
  /** Shows a clip in Windows Explorer. */
  showClip(id: number): void;
  /** Shows the file of the last export there. */
  showExport(): void;
  /** Opens the browser on a new project with this clip. `false` when it could not. */
  openInSelfcut(id: number): Promise<boolean>;
  /** Opens the folder of the clips. */
  showFolder(): void;
  pickFolder(current: string): Promise<string | null>;
  startEngine(): void;
  /** The documentation, in the browser. */
  openHelp(): void;
}
