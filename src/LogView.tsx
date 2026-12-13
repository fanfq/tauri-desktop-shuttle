import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { ArrowDownToLine, ArrowLeft, Eraser, Terminal } from "lucide-react";
import { RunButton, type ActionProps } from "./Controls";
import { native, useLiveList, type LogEntry } from "./native";
import type { Strings } from "./strings";

function logText(entry: LogEntry, t: Strings) {
  const text = entry.message;
  if (entry.stream !== "system") return text.replace(/\r?\n$/, "");
  if (text.startsWith("Started: ")) return t.started + " · " + text.slice(9);
  if (text === "Stopping...") return t.stopping;
  if (text === "Stopped") return t.stopped;
  if (text === "Completed") return t.completed;
  return text.replace(/^Failed/, t.failed);
}

const clock = new Intl.DateTimeFormat("en-GB", {hour:"2-digit", minute:"2-digit", second:"2-digit", hour12:false});

export function LogView(props: ActionProps & { back: () => void; onError: (reason:unknown) => void }) {
  const {config, t, back, onError, task} = props;
  const read = useCallback(() => native.logs(config.id), [config.id]);
  const entries = useLiveList("logs-changed", read, onError, config.id);
  const output = useRef<HTMLDivElement>(null);
  const [following, setFollowing] = useState(true);
  // 只在用户停留于底部时跟随，阅读历史输出期间不抢占滚动位置。
  useLayoutEffect(() => {
    const el = output.current!;
    if (following || !entries.length) el.scrollTop = el.scrollHeight;
    if (!entries.length) setFollowing(true);
  }, [entries, following]);

  return <main className="log-view">
    <header className="toolbar" data-tauri-drag-region>
      <button className="icon back" aria-label={t.back} title={t.back} onClick={back}><ArrowLeft size={20}/></button>
      <h1 title={config.name}>{config.name}</h1>
      {task && <span className="status">{task.stopping ? t.stopping : t.running}</span>}
      <div className="spacer"/>
      <button className="secondary" disabled={!entries.length}
        onClick={() => native.clear(config.id).catch(onError)}><Eraser size={15}/>{t.clearLogs}</button>
      <RunButton {...props} full/>
    </header>
    <code title={config.command} className="log-command">{config.command}</code>
    <div className="console">
      <div className="console-head"><Terminal size={15}/>{t.logs}<span className="spacer"/>{entries.length}</div>
      <div ref={output} className="output" role="log" aria-label={t.logs} aria-live="off" tabIndex={0}
        onScroll={event => {
          const el = event.currentTarget;
          setFollowing(el.scrollHeight - el.scrollTop - el.clientHeight < 24);
        }}>
        {!entries.length && <div className="console-empty">{config.runInTerminal ? t.terminalHint : t.noLogs}</div>}
        {entries.map((entry, index) => <div key={index} className="log-line">
          <time>{clock.format(entry.timestamp)}</time><span className={entry.stream}>{entry.stream}</span>
          <span>{logText(entry, t)}</span>
        </div>)}
      </div>
      {!following && <button className="jump" aria-label={t.lastLine} title={t.lastLine}
        onClick={() => setFollowing(true)}><ArrowDownToLine size={16}/></button>}
    </div>
  </main>;
}
