import { LoaderCircle, Play, Power, Square, SquareTerminal } from "lucide-react";
import type { Config, Task } from "./native";
import type { Strings } from "./strings";

export function Switch({label, checked, disabled, onChange}: {
  label: string; checked: boolean; disabled?: boolean; onChange: (value: boolean) => void;
}) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label}
    className="switch" disabled={disabled} onClick={() => onChange(!checked)}><span /></button>;
}

export function Flags({config, t}: {config: Config; t: Strings}) {
  return <>
    {config.runAtLogin && <span className="flag" title={t.runAtLogin} aria-label={t.runAtLogin}><Power size={13}/></span>}
    {config.runInTerminal && <span className="flag" title={t.terminal} aria-label={t.terminal}><SquareTerminal size={15}/></span>}
  </>;
}

export interface ActionProps {
  config: Config;
  task?: Task;
  busy: boolean;
  t: Strings;
  onRun: () => void;
}

export function RunButton({task, busy, t, onRun, full}: ActionProps & {full?: boolean}) {
  const waiting = task?.stopping || busy;
  const label = task?.stopping ? t.stopping : task ? t.stop : t.run;
  return <button type="button" className={["run", task ? "stop" : "", full ? "full" : ""].join(" ")}
      aria-label={label} title={label} disabled={waiting} onClick={onRun}>
    {waiting ? <LoaderCircle size={16} className="spin"/> : task
      ? <Square size={13} fill="currentColor" strokeWidth={3}/>
      : <Play size={15} fill="currentColor" strokeWidth={1.8}/>}
    {full && label}
  </button>;
}
