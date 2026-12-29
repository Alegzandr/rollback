import { type ReactNode, useEffect, useId, useRef, useState } from 'react';
import type { FolderQuestion, SettingChange, Snapshot, SoundDevice, SoundDevices } from '../shared/types.ts';
import { Dialog } from './Dialog.tsx';
import { gigabytes, rate, size } from './format.ts';
import { Icon } from './Icon.tsx';
import { shortcutOf } from './keys.ts';
import { call, Refused, useStore } from './store.ts';
import { Range } from './Range.tsx';
import { t } from './text.ts';

const GB = 1024 ** 3;
const LENGTHS = [15, 30, 60, 120, 180, 300, 480, 600, 900, 1200, 1800, 2400, 3600];
const SPACES = [10, 25, 50, 100, 150, 200, 300, 500, 750, 1000, 1500, 2000, 3000, 4000, 6000, 8000];
const HEIGHTS = [2160, 1440, 1080, 720];
/** A slider moves through many values: only the last one is written. */
const WRITE_MS = 400;

export function SettingsScreen() {
  const snapshot = useStore((s) => s.snapshot)!;
  const [failed, setFailed] = useState<SettingChange['key'] | null>(null);
  const timer = useRef(0);
  useEffect(() => () => clearTimeout(timer.current), []);

  const write = (change: SettingChange) => {
    setFailed(null);
    void call('settings.set', change).catch(() => setFailed(change.key));
  };
  const writeSoon = (change: SettingChange) => {
    clearTimeout(timer.current);
    timer.current = window.setTimeout(write, WRITE_MS, change);
  };
  const problem = (key: SettingChange['key']) => failed === key && t.settingFailed;

  return (
    <div className="content">
      <header className="page-header">
        <h1>{t.settings}</h1>
      </header>
      <main className="settings">
        <Figures snapshot={snapshot} />
        <Section title={t.saving}>
          <ShortcutRow current={snapshot.settings.shortcut} />
          <LengthRow snapshot={snapshot} write={writeSoon} problem={problem('clipSeconds')} />
          <FolderRow snapshot={snapshot} />
        </Section>
        <Section title={t.picture}>
          <RateRow snapshot={snapshot} write={write} problem={problem('fps')} />
          <ResolutionRow snapshot={snapshot} write={write} problem={problem('resolution')} />
        </Section>
        <SoundSection snapshot={snapshot} write={write} problem={problem} />
        <Section title={t.cleanup}>
          <SpaceRow snapshot={snapshot} write={writeSoon} problem={problem('maxSpace')} />
        </Section>
      </main>
    </div>
  );
}

function Figures({ snapshot }: { snapshot: Snapshot }) {
  const { engineMemory, status, settings } = snapshot;
  const figures = [
    [t.engine, size(engineMemory)],
    [t.bufferFor(settings.clipSeconds), size(status.neededBytes)],
    [t.interfacePlaying, t.closed],
  ];
  return (
    <div className="figures">
      {figures.map(([label, value]) => (
        <div key={label}>
          <div className="label">{label}</div>
          <div className="key-figure">{value}</div>
        </div>
      ))}
    </div>
  );
}

/** The title on the left, like a day of the timeline, and its settings on the right. */
function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section>
      <h2>{title}</h2>
      <div>{children}</div>
    </section>
  );
}

interface RowProps {
  id?: string;
  name: string;
  help: ReactNode;
  failed?: string | false | null;
  children: ReactNode;
}

function Row({ id, name, help, failed, children }: RowProps) {
  return (
    <div className="setting">
      <div>
        {id ? (
          <label htmlFor={id}>{name}</label>
        ) : (
          <div className="name ellipsis" title={name}>
            {name}
          </div>
        )}
        <div className={failed ? 'muted failed' : 'muted'} aria-live="polite">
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
  const [refused, setRefused] = useState(false);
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
      call('settings.set', { key: 'shortcut', value: shortcut }).catch(() => setRefused(true));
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
    <Row id={id} name={t.shortcut} help={t.shortcutHelp} failed={refused && t.shortcutRefused}>
      <button
        id={id}
        type="button"
        className="button secondary"
        aria-pressed={listening}
        onClick={() => {
          setRefused(false);
          setListening(true);
        }}
      >
        {listening ? t.pressKey : current.replaceAll('+', ' + ')}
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
  const possible = LENGTHS.filter((seconds) => status.maxSeconds === 0 || seconds <= status.maxSeconds);
  const steps = withValue(possible, length);
  const part = length / settings.clipSeconds;
  return (
    <Row
      id={id}
      name={t.clipLength(length)}
      help={t.clipLengthHelp(status.neededBytes * part, status.clipBytes * part, status.maxSeconds)}
      failed={problem}
    >
      <Range
        id={id}
        max={steps.length - 1}
        value={steps.indexOf(length)}
        aria-valuetext={t.clipLength(length)}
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
  const { status, settings } = snapshot;
  // Whole parts of the refresh rate: any other rate would repeat some pictures and skip others.
  const rates = [1, 2, 3, 4, 5, 6, 8].map((part) => status.screenHz / part).filter((fps) => fps >= 30 && Number.isInteger(fps));
  const part = Math.max(1, Math.round(status.screenHz / status.autoFps));
  const help = settings.fps ? t.frameRateOwn : t.frameRateWhy(rate(status.autoFps), rate(status.screenHz), part);
  return (
    <Row id={id} name={t.frameRate} help={help} failed={problem}>
      <select
        id={id}
        value={settings.fps ?? 'auto'}
        onChange={(event) =>
          write({ key: 'fps', value: event.target.value === 'auto' ? null : Number(event.target.value) })
        }
      >
        <option value="auto">{t.frameRateAuto(rate(status.autoFps))}</option>
        {withValue(rates, settings.fps ?? status.screenHz)
          .reverse()
          .map((fps) => (
            <option key={fps} value={fps}>
              {rate(fps)}
            </option>
          ))}
      </select>
    </Row>
  );
}

function ResolutionRow({ snapshot, write, problem }: SettingProps) {
  const id = useId();
  const { screenWidth, screenHeight } = snapshot.status;
  const chosen = snapshot.settings.resolution;
  const heights = HEIGHTS.filter((height) => height < screenHeight);
  if (chosen && !heights.includes(chosen)) heights.push(chosen);
  // Same rounding as in the engine.
  const widthFor = (height: number) => Math.round((screenWidth * height) / screenHeight) & ~3;
  const help = chosen ? t.resolutionOwn : t.resolutionWhy(screenWidth, screenHeight);
  return (
    <Row id={id} name={t.resolution} help={help} failed={problem}>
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
  problem: (key: SettingChange['key']) => string | false;
}

function SoundSection({ snapshot, write, problem }: SoundProps) {
  const [devices, setDevices] = useState<SoundDevices | null>(null);
  useEffect(() => {
    const ask = () => void call('sound.devices').then(setDevices, () => {});
    ask();
    // A headset is often plugged after looking for it here.
    window.addEventListener('focus', ask);
    return () => window.removeEventListener('focus', ask);
  }, []);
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
    </Section>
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
    : chosen !== null
      ? t.deviceOwn
      : devices && !byDefault
        ? t.deviceNone
        : t.deviceWhy;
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
  const { space, settings, status } = snapshot;
  const [limit, setLimit] = useDraft(space.limit);
  const steps = withValue(
    SPACES.map((step) => step * GB).filter((step) => step <= space.disk),
    limit,
  );
  const count = status.clipBytes > 0 ? Math.floor(limit / status.clipBytes) : 0;
  const automatic = settings.maxSpace === null && limit === space.limit;
  return (
    <Row
      id={id}
      name={t.maxSpace(limit)}
      help={(automatic ? t.maxSpaceWhy(limit) : '') + t.maxSpaceHelp(count, settings.clipSeconds)}
      failed={problem}
    >
      <Range
        id={id}
        max={steps.length - 1}
        value={steps.indexOf(limit)}
        aria-valuetext={gigabytes(limit)}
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
      : t.freeSpace(space.free)
    : !over
      ? t.moving(move.done, move.clips)
      : move.stopped
        ? t.moveStopped
        : t.moved(move.done, move.failed);
  return (
    <Row
      name={t.clipsFolder(folder.path)}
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
