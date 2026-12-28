import { type Destination, DESTINATIONS, type Export, type ExportPlan } from '../../shared/types.ts';
import { rate, size } from '../format.ts';
import { call, go, useStore } from '../store.ts';
import { t } from '../text.ts';
import { Sound } from './Sound.tsx';

export type Plans = Partial<Record<Destination, ExportPlan>>;

interface Props {
  plans: Plans;
  hasMicrophone: boolean;
  /** The export of this clip that is under way, for any destination. */
  running: Export | undefined;
  /** This destination is already on its way. */
  waiting: boolean;
  onExport: () => void;
}

/** Where the clip goes, what each place makes of it, and its sound. */
export function ExportPanel({ plans, hasMicrophone, running, waiting, onExport }: Props) {
  const destination = useStore((s) => s.ui.destination);
  const pcVolume = useStore((s) => s.ui.pcVolume);
  const micVolume = useStore((s) => s.ui.micVolume);
  return (
    <aside className="export-panel" aria-label={t.exportFor}>
      <div className="scroll">
        <div className="destinations" role="group" aria-label={t.exportFor}>
          {DESTINATIONS.map((name) => {
            const plan = plans[name];
            return (
              <button key={name} type="button" aria-pressed={name === destination} onClick={() => go({ destination: name })}>
                <span className="grow">
                  <span className="name">{t[name]}</span>
                  <span className={plan?.tooLong ? 'muted refused' : 'muted'}>{plan ? outcome(plan, name) : ' '}</span>
                </span>
                {plan && !plan.tooLong && <span className="figure">{size(plan.size)}</span>}
              </button>
            );
          })}
        </div>
        <div className="sounds">
          <Sound label={t.pc} icon="volume-2" mutedIcon="volume-x" volume={pcVolume} onChange={(v) => go({ pcVolume: v })} />
          {hasMicrophone && (
            <Sound label={t.microphone} icon="mic" mutedIcon="mic-off" volume={micVolume} onChange={(v) => go({ micVolume: v })} />
          )}
        </div>
      </div>
      <div className="export">
        {running && (
          <div className="progress" role="status">
            <span className="muted grow">{running.state === 'waiting' ? t.exportWaiting : t.exporting(running.progress)}</span>
            <button type="button" className="button ghost small" onClick={() => void call('export.cancel', running.id)}>
              {t.cancel}
            </button>
            <div className="gauge">
              <div style={{ width: `${running.progress * 100}%` }} />
            </div>
          </div>
        )}
        <button
          type="button"
          className="button primary wide"
          disabled={waiting || plans[destination]?.tooLong === true}
          onClick={onExport}
        >
          {t.export}
        </button>
      </div>
    </aside>
  );
}

function outcome(plan: ExportPlan, destination: Destination): string {
  if (plan.tooLong) return t.tooLong(plan.maxLength ?? 0);
  if (destination === 'original') return t.originalQuality;
  return t.plan(plan.width, plan.height, Number(rate(plan.fps).replace(',', '.')));
}
