import { type ReactNode, useEffect, useId, useRef, useState } from 'react';
import type { Calls, FolderQuestion, SettingChange, Snapshot, SoundDevice } from '../shared/types.ts';
import { Dialog } from './Dialog.tsx';
import { duration, gigabytes, percent, rate } from './format.ts';
import { Icon } from './Icon.tsx';
import { problemOf, shortcutOf } from './keys.ts';
import { lengthsFor, weight } from './lengths.ts';
import { call, Refused, setSetting, useStore } from './store.ts';
import { Slider } from './Slider.tsx';
import { shortcutName, t } from './text.ts';

const GB = 1024 ** 3;
const SPACES = [10, 25, 50, 100, 150, 200, 300, 500, 750, 1024, 1536, 2048, 3072, 4096, 6144, 8192];
const HEIGHTS = [2160, 1440, 1080, 720];
const VOLUMES = Array.from({ length: 21 }, (_, step) => step * 5);
/** What every site and player takes, up to the limit of the engine. */
const RATES = [30, 60, 120];
/** A slider moves through many values: only the last one is written. */
const WRITE_MS = 400;
/** The sound is heard as soon as the thumb pauses. Any sooner, it would stutter. */
const HEAR_MS = 100;

type Asked = 'sound.devices' | 'startup.get';
/** The last ones: the next visit starts with them. */
const answers = new Map<Asked, unknown>();
const known = <M extends Asked>(method: M) => (answers.get(method) ?? null) as Calls[M][1] | null;

async function askAgain<M extends Asked>(method: M): Promise<Calls[M][1]> {
  const answer = await (call as (method: Asked) => Promise<Calls[M][1]>)(method);
  answers.set(method, answer);
  return answer;
}

/** When the mouse reaches the menu: the screen opens with its values in it. */
export function prepareSettings(): void {
  for (const method of ['sound.devices', 'startup.get'] as const) void askAgain(method).catch(() => {});
}

/** What Windows says, asked again each time the window is back in front. */
function useAsked<M extends Asked>(method: M) {
  const [answer, setAnswer] = useState(() => known(method));
  useEffect(() => {
    const ask = () => void askAgain(method).then(setAnswer, () => {});
    ask();
    window.addEventListener('focus', ask);
    return () => window.removeEventListener('focus', ask);
  }, [method]);
  const set = (value: Calls[M][1]) => {
    answers.set(method, value);
    setAnswer(value);
  };
  return [answer, set] as const;
}

export function SettingsScreen() {
  const snapshot = useStore((s) => s.snapshot)!;
  const [failed, setFailed] = useState<SettingChange['key'] | null>(null);
  /** The last value of each slider, until it is written. */
  const waiting = useRef(new Map<SettingChange['key'], SettingChange>());
  const timer = useRef(0);

  const write = (change: SettingChange) => {
    setFailed(null);
    setSetting(change).catch(() => setFailed(change.key));
  };
  const writeSoon = (change: SettingChange) => {
    waiting.current.set(change.key, change);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(writeWaiting, WRITE_MS);
  };
  const writeWaiting = () => {
    clearTimeout(timer.current);
    for (const change of waiting.current.values()) write(change);
    waiting.current.clear();
  };
  // Leaving the screen right after a change must not lose it.
  useEffect(() => writeWaiting, []);
  const problem = (key: SettingChange['key']) => failed === key && t.settingFailed;

  return (
    <div className="content">
      <main className="settings">
        <h1>{t.settings}</h1>
        <Section title={t.recording}>
          <ShortcutRow current={snapshot.settings.shortcut} />
          <LengthRow snapshot={snapshot} write={writeSoon} problem={problem('clipSeconds')} />
          <ResolutionRow snapshot={snapshot} write={write} problem={problem('resolution')} />
          <RateRow snapshot={snapshot} write={write} problem={problem('fps')} />
        </Section>
        <SoundSection snapshot={snapshot} write={write} writeSoon={writeSoon} problem={problem} />
        <Section title={t.storage}>
          <FolderRow snapshot={snapshot} />
          <SpaceRow snapshot={snapshot} write={writeSoon} problem={problem('maxSpace')} />
        </Section>
        <Section title={t.startup}>
          <StartupRow />
        </Section>
        <p className="muted">{t.footprint(snapshot.engineMemory)}</p>
        <button type="button" className="button secondary help" onClick={() => window.rollback.openHelp()}>
          <Icon name="external-link" size={16} />
          {t.help}
        </button>
      </main>
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2>{title}</h2>
      <div className="card">{children}</div>
    </section>
  );
}

interface RowProps {
  id?: string;
  name: string;
  /** Only what helps to choose, in a few words. */
  help?: ReactNode;
  failed?: string | false | null;
  children: ReactNode;
}

function Row({ id, name, help, failed, children }: RowProps) {
  return (
    <div className="setting">
      <div className="grow">
        {id ? <label htmlFor={id}>{name}</label> : <div className="name">{name}</div>}
        <div className={failed ? 'help failed' : 'help'} aria-live="polite">
          {failed || help}
        </div>
      </div>
      {children}
    </div>
  );
}

function ShortcutRow({ current }: { current: string }) {
  const id = useId();
  const [listening, setListening] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  useEffect(() => {
    if (!listening) return;
    const onKey = (event: KeyboardEvent) => {
      event.preventDefault();
      event.stopPropagation();
      if (event.key === 'Escape') return setListening(false);
      const shortcut = shortcutOf(event);
      // A modifier alone: the rest of the combination is coming.
      if (shortcut === null) return;
      setListening(false);
      if (shortcut === current) return;
      const problem = problemOf(shortcut);
      if (problem) return setRefused(problem === 'typing' ? t.shortcutTyping : t.shortcutWindows);
      setSetting({ key: 'shortcut', value: shortcut }).catch(() => setRefused(t.shortcutRefused));
    };
    const stop = () => setListening(false);
    window.addEventListener('keydown', onKey, true);
    window.addEventListener('blur', stop);
    return () => {
      window.removeEventListener('keydown', onKey, true);
      window.removeEventListener('blur', stop);
    };
  }, [listening, current]);
  return (
    <Row id={id} name={t.shortcut} failed={refused}>
      <button
        id={id}
        type="button"
        className="button secondary"
        aria-pressed={listening}
        onClick={() => {
          setRefused(null);
          setListening(true);
        }}
        onBlur={() => setListening(false)}
      >
        {listening ? t.pressKey : shortcutName(current)}
      </button>
    </Row>
  );
}

interface SettingProps {
  snapshot: Snapshot;
  write: (change: SettingChange) => void;
  problem: string | false;
}

/** The value under the thumb of a slider, until the engine confirms it. */
function useDraft(value: number): [number, (value: number) => void] {
  const [draft, setDraft] = useState<number | null>(null);
  useEffect(() => setDraft(null), [value]);
  return [draft ?? value, setDraft];
}

/** The known steps, with the current value among them. */
const withValue = (steps: number[], value: number) => [...new Set([...steps, value])].sort((a, b) => a - b);

function LengthRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const { status, settings } = snapshot;
  const [length, setLength] = useDraft(settings.clipSeconds);
  const steps = withValue(lengthsFor(status), length);
  return (
    <Row
      id={id}
      name={t.clipLength}
      help={t.clipLengthHelp(weight(length, status.busyRate, status))}
      failed={problem}
    >
      <Slider
        id={id}
        text={duration(length)}
        max={steps.length - 1}
        value={steps.indexOf(length)}
        onValue={(value) => {
          const seconds = steps[value]!;
          setLength(seconds);
          write({ key: 'clipSeconds', value: seconds });
        }}
      />
    </Row>
  );
}

function RateRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const { fps } = snapshot.settings;
  const hz = snapshot.status.screenHz;
  const rates = RATES.filter((rate) => rate <= hz);
  return (
    <Row id={id} name={t.frameRate} failed={problem}>
      <select id={id} value={fps} onChange={(event) => write({ key: 'fps', value: Number(event.target.value) })}>
        {withValue(rates, fps)
          .reverse()
          .map((choice) => (
            <option key={choice} value={choice}>
              {rate(choice)}
            </option>
          ))}
      </select>
    </Row>
  );
}

function ResolutionRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const { screenWidth, screenHeight } = snapshot.status;
  const heights = HEIGHTS.filter((height) => height < screenHeight);
  let chosen = snapshot.settings.resolution;
  // The engine never makes a picture larger than the screen.
  if (chosen !== null && screenHeight > 0 && chosen >= screenHeight) chosen = null;
  if (chosen !== null && !heights.includes(chosen)) heights.push(chosen);
  // Same rounding as in the engine.
  const widthFor = (height: number) => Math.round((screenWidth * height) / screenHeight) & ~3;
  return (
    <Row id={id} name={t.resolution} failed={problem}>
      <select
        id={id}
        value={chosen ?? 'native'}
        onChange={(event) =>
          write({ key: 'resolution', value: event.target.value === 'native' ? null : Number(event.target.value) })
        }
      >
        <option value="native">{t.resolutionNative(screenWidth, screenHeight)}</option>
        {heights.map((height) => (
          <option key={height} value={height}>
            {widthFor(height)} x {height}
          </option>
        ))}
      </select>
    </Row>
  );
}

interface SoundProps {
  snapshot: Snapshot;
  write: (change: SettingChange) => void;
  writeSoon: (change: SettingChange) => void;
  problem: (key: SettingChange['key']) => string | false;
}

function SoundSection({ snapshot, write, writeSoon, problem }: SoundProps) {
  // A headset is often plugged after looking for it here.
  const [devices] = useAsked('sound.devices');
  const { soundDevice, microphoneDevice } = snapshot.settings;
  return (
    <Section title={t.sound}>
      <DeviceRow
        name={t.soundDevice}
        devices={devices?.outputs}
        chosen={soundDevice}
        problem={problem('soundDevice')}
        onChoose={(value) => write({ key: 'soundDevice', value })}
      />
      <DeviceRow
        name={t.microphoneDevice}
        devices={devices?.microphones}
        chosen={microphoneDevice}
        problem={problem('microphoneDevice')}
        onChoose={(value) => write({ key: 'microphoneDevice', value })}
      />
      <VolumeRow snapshot={snapshot} write={writeSoon} problem={problem('alertVolume')} />
    </Section>
  );
}

/** Heard while it is chosen. The engine plays it, which keeps it out of the clips. */
function VolumeRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const [volume, setVolume] = useDraft(snapshot.settings.alertVolume);
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);
  const steps = withValue(VOLUMES, volume);
  return (
    <Row id={id} name={t.alertVolume} help={t.alertVolumeHelp} failed={problem}>
      <Slider
        id={id}
        text={percent(volume)}
        max={steps.length - 1}
        value={steps.indexOf(volume)}
        onValue={(value) => {
          const chosen = steps[value]!;
          setVolume(chosen);
          clearTimeout(timer.current);
          timer.current = window.setTimeout(() => void call('alert.preview', chosen).catch(() => {}), HEAR_MS);
          write({ key: 'alertVolume', value: chosen });
        }}
      />
    </Row>
  );
}

interface DeviceProps {
  name: string;
  /** `undefined` until Windows has answered. */
  devices: SoundDevice[] | undefined;
  chosen: string | null;
  problem: string | false;
  onChoose: (id: string | null) => void;
}

function DeviceRow({ name, devices, chosen, problem, onChoose }: DeviceProps) {
  const id = useId();
  const byDefault = devices?.find((device) => device.isDefault)?.name;
  const unplugged = chosen !== null && devices !== undefined && !devices.some((device) => device.id === chosen);
  const help = unplugged
    ? t.deviceUnplugged(byDefault)
    : chosen === null && devices && !byDefault
      ? t.deviceNone
      : undefined;
  return (
    <Row id={id} name={name} help={help} failed={problem}>
      <select id={id} value={chosen ?? ''} onChange={(event) => onChoose(event.target.value || null)}>
        <option value="">{t.deviceAuto(byDefault)}</option>
        {unplugged && <option value={chosen}>{t.deviceMissing}</option>}
        {devices?.map((device) => (
          <option key={device.id} value={device.id}>
            {device.name}
          </option>
        ))}
      </select>
    </Row>
  );
}

function SpaceRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const { space, status } = snapshot;
  const [limit, setLimit] = useDraft(space.limit);
  const steps = withValue(
    SPACES.map((step) => step * GB).filter((step) => step <= space.disk),
    limit,
  );
  const clip = weight(snapshot.settings.clipSeconds, status.clipRate, status);
  const count = clip > 0 ? Math.floor(limit / clip) : 0;
  return (
    <Row
      id={id}
      name={t.maxSpace}
      help={t.maxSpaceHelp(count)}
      failed={problem}
    >
      <Slider
        id={id}
        text={gigabytes(limit)}
        max={steps.length - 1}
        value={steps.indexOf(limit)}
        onValue={(value) => {
          const bytes = steps[value]!;
          setLimit(bytes);
          write({ key: 'maxSpace', value: bytes });
        }}
      />
    </Row>
  );
}

function FolderRow({ snapshot }: { snapshot: Snapshot }) {
  const { folder, space, move } = snapshot;
  const [question, setQuestion] = useState<FolderQuestion | null>(null);
  const [refused, setRefused] = useState(false);
  const over = move?.over === true;
  // Said once: the next visit starts afresh.
  useEffect(() => {
    if (over) return () => void call('move.acknowledge').catch(() => {});
  }, [over]);

  const change = async (path: string, moveClips?: boolean) => {
    setQuestion(null);
    try {
      setQuestion(await call('folder.change', moveClips === undefined ? { path } : { path, moveClips }));
    } catch (error) {
      if (error instanceof Refused) setRefused(true);
    }
  };
  const pick = async () => {
    setRefused(false);
    const path = await window.rollback.pickFolder(folder.path);
    if (path) await change(path);
  };

  const help = !move
    ? folder.missing
      ? t.folderMissing(folder.path)
      : t.folderAndSpace(folder.path, space.free)
    : !over
      ? t.moving(move.done, move.clips)
      : move.stopped
        ? t.moveStopped
        : t.moved(move.done, move.failed);
  return (
    <Row
      name={t.clipsFolder}
      help={
        <>
          {help}
          {move && !over && (
            <div className="gauge">
              <div style={{ width: `${(move.done / move.clips) * 100}%` }} />
            </div>
          )}
        </>
      }
      failed={refused && t.folderNotWritable}
    >
      {move && !over ? (
        <button type="button" className="button secondary" onClick={() => void call('move.stop').catch(() => {})}>
          {t.stop}
        </button>
      ) : (
        <button type="button" className="button secondary" onClick={() => void pick()}>
          <Icon name="folder-open" size={16} />
          {t.change}
        </button>
      )}
      {question && (
        <Dialog title={t.moveTitle(question.folder)} onCancel={() => setQuestion(null)}>
          <p>{t.moveText(question.clips, question.size, folder.path, question.folder)}</p>
          {question.missingSpace > 0 && (
            <p className="danger">{t.moveNoRoom(question.missingSpace, question.folder)}</p>
          )}
          <div className="dialog-buttons">
            <button type="button" className="button ghost" onClick={() => setQuestion(null)}>
              {t.cancel}
            </button>
            <button type="button" className="button secondary" onClick={() => void change(question.folder, false)}>
              {t.leaveClips}
            </button>
            <button
              type="button"
              className="button primary"
              disabled={question.missingSpace > 0}
              onClick={() => void change(question.folder, true)}
            >
              {t.moveClips}
            </button>
          </div>
        </Dialog>
      )}
    </Row>
  );
}

/** Windows keeps this one, and its task manager can change it too. */
function StartupRow() {
  const id = useId();
  const [on, setOn] = useAsked('startup.get');
  const [failed, setFailed] = useState(false);
  const change = (start: boolean) => {
    setOn(start);
    setFailed(false);
    call('startup.set', start).then(setOn, () => {
      setOn(!start);
      setFailed(true);
    });
  };
  return (
    <Row id={id} name={t.startWithWindows} help={t.startWithWindowsHelp} failed={failed && t.settingFailed}>
      <input
        // Takes its first value without sliding to it.
        key={on === null ? 'unknown' : 'known'}
        id={id}
        type="checkbox"
        role="switch"
        className="switch"
        checked={on ?? false}
        disabled={on === null}
        onChange={(event) => change(event.target.checked)}
      />
    </Row>
  );
}
