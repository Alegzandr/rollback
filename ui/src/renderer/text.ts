import { en, type Texts } from './en.ts';
import { fr } from './fr.ts';

export const t: Texts = window.rollback.language === 'fr' ? fr : en;

/** "Ctrl + F8", with the names written on the keyboard. */
export const shortcutName = (shortcut: string): string =>
  shortcut
    .split('+')
    .map((key) => t.keyNames[key] ?? key)
    .join(' + ');

const KNOWN_GAMES: Record<string, string> = {
  desktop: t.desktop,
  cs2: 'CS2',
  'valorant-win64-shipping': 'Valorant',
  r5apex: 'Apex Legends',
  r5apex_dx12: 'Apex Legends',
  'osu!': 'osu!',
  'league of legends': 'League of Legends',
  'fortniteclient-win64-shipping': 'Fortnite',
  overwatch: 'Overwatch',
  rocketleague: 'Rocket League',
  'marvel-win64-shipping': 'Marvel Rivals',
  gta5: 'GTA V',
  eldenring: 'Elden Ring',
};

/** Clips are named after the program, which is not always the name that players know. */
export function appName(app: string): string {
  const known = KNOWN_GAMES[app.toLowerCase()];
  if (known) return known;
  const name = app.replace(/-Win(64|32|GDK)-Shipping$/i, '').replace(/[_-](x64|dx11|dx12|win64)$/i, '');
  return name.charAt(0).toUpperCase() + name.slice(1);
}
