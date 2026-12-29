// Every text of the interface in English. fr.ts has the same keys: a missing one fails the build.

import { duration, exact, gigabytes, percent, size } from './format.ts';

const clips = (count: number) => (count === 1 ? '1 clip' : `${count} clips`);

export const en = {
  // Menu
  clips: 'Clips',
  favorites: 'Favorites',
  settings: 'Settings',
  menu: 'Menu',
  space: 'Space',
  spaceHelp: 'Change the maximum space',
  spaceUsed: (used: number, limit: number) => `${size(used)} of ${gigabytes(limit)}`,

  // Gallery
  view: 'View',
  timeline: 'Timeline',
  list: 'List',
  day: 'Day',
  today: 'Today',
  clipCount: clips,
  yesterday: 'Yesterday',
  earlier: 'Earlier',
  desktop: 'Desktop',
  openFolder: 'Open folder',
  goToMonth: 'Go to month',
  game: 'Game',
  allGames: 'All games',
  time: 'Time',
  length: 'Length',
  size: 'Size',
  favorite: 'Favorite',
  favoriteHelp: 'Favorite: never deleted',
  missing: 'Missing',
  preview: 'Preview',
  adjust: 'Adjust',
  recorded: (seconds: number) => `${duration(seconds)} recorded`,
  keptOf: (seconds: number, whole: number) => `${exact(seconds)}, out of ${duration(whole)} recorded`,
  clipName: (app: string, when: string) => `${app}, ${when}`,
  empty: (key: string) => `Press ${key} during a game to save your first clip.`,
  changeKey: 'Change the key',
  noFavorites: 'Star a clip to keep it forever. It will show up here.',
  allClips: 'See all clips',
  noEngine: 'The Rollback engine does not answer. The clips already saved are safe.',
  startEngine: 'Restart the engine',

  // Warnings in the gallery
  shortcutTaken: (key: string) => `${key} is used by another program.`,
  shortcutTakenHelp: 'Rollback cannot save clips until you close it or pick another key.',
  diskFull: 'The last clip was not saved: the disk is full.',
  diskFullHelp: 'Rollback always leaves 5 GB free. Make some room, for example by emptying the recycle bin.',
  notSaved: 'The last clip was not saved.',
  notSavedHelp: 'The next one will be tried normally.',
  gameHidden: (app: string) => `${app} is hiding from recordings, so the last clip does not show it.`,
  gameHiddenHelp: 'Restarting the game usually fixes it.',
  folderMissing: (path: string) => `The folder ${path} cannot be found.`,
  folderMissingHelp: (path: string) =>
    `Meanwhile, your clips go to ${path}. Plug the disk back in or choose another folder.`,
  changeFolder: 'Change folder',
  favoritesFull: (used: number, limit: number) => `Your favorites take ${gigabytes(used)} of ${gigabytes(limit)}.`,
  favoritesFullHelp: 'Cleanup is paused and new clips go over the limit. Sort through your favorites.',
  seeFavorites: 'See favorites',
  recycleFailed: 'Windows refused to put a clip in the recycle bin.',
  recycleFailedHelp: 'The clip was kept. Rollback never deletes one permanently.',
  diskLow: (free: number) => `Only ${gigabytes(free)} left on this disk.`,
  diskLowHelp: 'Empty the recycle bin before saving stops.',
  overLimit: (count: number) => `${clips(count)} over the limit.`,
  overLimitHelp: 'They leave little by little, each time you save.',
  cleanNow: 'Clean now',
  cleanTitle: (count: number) => `Send ${clips(count)} to the recycle bin?`,
  cleanText: (bytes: number) => `This removes ${size(bytes)}. Clips without a kept moment go first, never your favorites.`,
  clean: 'Clean',

  // Re-cut
  back: 'Clips',
  lastSeconds: 'The last seconds',
  whole: 'All',
  keep: 'Keep this moment',
  alreadyKept: 'This moment is kept',
  kept: (bytes: number) => `Moment kept, ${size(bytes)}`,
  keptHelp: 'The whole recording is still there.',
  hintFrame: 'Drag the frame, pull an edge to show more.',
  exportTo: 'Export, if you want to',
  export: (destination: string) => `Export for ${destination}`,
  cancel: 'Cancel',
  exporting: (progress: number) => `Exporting, ${percent(progress)}`,
  exportWaiting: 'Waiting for the export in progress.',
  stepBack: 'Back 0.1 s',
  stepForward: 'Forward 0.1 s',
  play: 'Play the selection',
  pause: 'Pause',
  startHere: 'Start here',
  endHere: 'End here',
  recenter: 'Recenter',
  stretch: 'Stretch to 16:9',
  moment: 'Your clip',
  discord: 'Discord',
  youtube: 'YouTube',
  x: 'X',
  vertical: 'TikTok, Reels, Shorts',
  chooseSelection: 'Choose the selection',
  verticalFrame: 'Vertical frame, arrow keys to move it',
  verticalPreview: 'Vertical preview',
  lossless: 'Full quality, instant',
  plan: (width: number, height: number, fps: number) =>
    `${width} x ${height}, ${fps} fps`,
  tooLong: (seconds: number) => `Too long, ${exact(seconds)} at most`,
  pc: 'PC',
  microphone: 'Microphone',
  mute: (track: string) => `Mute: ${track}`,
  unmute: (track: string) => `Unmute: ${track}`,
  muted: 'Muted',
  cannotPlay: 'This clip cannot be played.',
  clipMissing: 'This clip cannot be found. Its disk may be unplugged.',

  // Results
  exported: (destination: string, bytes: number) => `${destination} file ready, ${size(bytes)}`,
  exportedHelp: 'Its folder is open.',
  exportFailed: 'The export failed.',
  exportDiskFull: 'The export was not made: the disk is full.',
  exportClipMissing: 'The export was not made: the clip cannot be found.',
  exportFailedHelp: 'Your clip is intact.',
  close: 'Close',

  // Settings
  engine: 'Engine',
  bufferFor: (seconds: number) => `Buffer for ${duration(seconds)}`,
  interfacePlaying: 'Interface while you play',
  closed: 'Closed',
  saving: 'Saving',
  shortcut: 'Shortcut',
  shortcutHelp: 'A key or a combination.',
  pressKey: 'Press a key',
  shortcutRefused: 'This key cannot be used. Pick another one.',
  clipLength: (seconds: number) => `Clip length: ${duration(seconds)}`,
  clipLengthHelp: (memory: number, clip: number, max: number) =>
    `${size(memory)} of memory while you play, ${size(clip)} per clip. Longest on this PC: ${duration(max)}.`,
  clipsFolder: (path: string) => `Clips folder: ${path}`,
  freeSpace: (free: number) => `${gigabytes(free)} free on this disk.`,
  folderNotWritable: 'Rollback cannot write in this folder. The previous one is kept.',
  change: 'Change',
  stop: 'Stop',
  moving: (done: number, total: number) =>
    `Moving: ${done} of ${clips(total)}. You can close the window or play, it goes on after your game.`,
  moved: (count: number, failed: number) =>
    failed ? `${clips(count)} moved. ${clips(failed)} could not be, and stay where they are.` : `${clips(count)} moved.`,
  moveStopped: 'Move stopped. The remaining clips are still in the gallery.',
  moveTitle: (path: string) => `Move your clips to ${path}?`,
  moveText: (count: number, bytes: number, from: string, to: string) =>
    `You have ${clips(count)} in ${from}, ${size(bytes)}. If you leave them, they stay visible in the gallery. New clips will go to ${to}.`,
  moveNoRoom: (bytes: number, to: string) => `${size(bytes)} are missing in ${to} to move them.`,
  moveClips: 'Move clips',
  leaveClips: 'Leave clips',
  picture: 'Picture',
  frameRate: 'Frames per second',
  frameRateAuto: (fps: string) => `Auto (${fps})`,
  frameRateWhy: (fps: string, hz: string, part: number) =>
    part === 1
      ? `Chosen: ${fps}, like your screen.`
      : part === 2
        ? `Chosen: ${fps}, half of your ${hz} Hz screen.`
        : `Chosen: ${fps}, a ${ordinal(part)} of your ${hz} Hz screen.`,
  frameRateOwn: 'Your choice. More is smoother and takes more memory.',
  resolution: 'Resolution',
  resolutionNative: (width: number, height: number) => `Native (${width} x ${height})`,
  resolutionWhy: (width: number, height: number) => `Chosen: ${width} x ${height}, the one of your screen.`,
  resolutionOwn: 'Your choice. Lower takes less memory.',
  sound: 'Sound',
  soundDevice: 'Sound to record',
  microphoneDevice: 'Microphone',
  deviceAuto: (name: string | undefined) => (name ? `Auto (${name})` : 'Auto'),
  deviceWhy: 'Follows Windows, even if you change it while you play.',
  deviceOwn: 'Your choice. If you unplug it, Rollback follows Windows until it is back.',
  deviceUnplugged: (name: string | undefined) =>
    name ? `Your choice is unplugged. Meanwhile, Rollback records ${name}.` : 'Your choice is unplugged.',
  deviceMissing: 'Unplugged device',
  deviceNone: 'Nothing is plugged in.',
  cleanup: 'Cleanup',
  maxSpace: (bytes: number) => `Maximum space: ${gigabytes(bytes)}`,
  maxSpaceWhy: (bytes: number) => `Chosen for this disk: ${gigabytes(bytes)}. `,
  maxSpaceHelp: (count: number, seconds: number) =>
    `About ${count} clips of ${duration(seconds)}. Past it, clips without a kept moment leave first. Never your favorites.`,
  settingFailed: 'This setting could not be saved.',

  // Dates
};

function ordinal(part: number): string {
  return { 3: 'third', 4: 'quarter', 5: 'fifth', 6: 'sixth' }[part] ?? `1/${part}`;
}

export type Texts = typeof en;
