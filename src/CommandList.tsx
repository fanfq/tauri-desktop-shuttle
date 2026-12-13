import { Activity, FolderClosed, Pencil, Play, Plus, ScrollText, Search, SearchX, Trash2, X } from "lucide-react";
import type { RefObject } from "react";
import { Flags, RunButton, type ActionProps } from "./Controls";
import type { Config } from "./native";
import type { Strings } from "./strings";

interface Props {
  t: Strings;
  title: string;
  visible: Config[];
  running: boolean;
  query: string;
  changeQuery: (query: string) => void;
  search: RefObject<HTMLInputElement | null>;
  action: (config: Config) => ActionProps;
  onEdit: (config?: Config) => void;
  onDelete: (config: Config) => void;
  onLogs: (id: string) => void;
  onImport: () => void;
  showAll: () => void;
}

function Empty({ t, query, running, changeQuery, onImport, showAll, onEdit }: Props) {
  if (query.trim() || running) return <section className="empty">
    <div className="empty-icon">{query.trim() ? <SearchX/> : <Activity/>}</div>
    <h2>{query.trim() ? t.noMatches : t.noRunning}</h2>
    {!query.trim() && <p>{t.noRunningHint}</p>}
    <button className="secondary" onClick={() => query.trim() ? changeQuery("") : showAll()}>
      {query.trim() ? t.clearSearch : t.showAll}
    </button>
  </section>;
  return <section className="empty">
    <div className="illustration" aria-hidden="true">
      <div className="mini-window"><i/><i/><i/><b>❯</b><em/></div>
      <div className="mini-play"><Play fill="currentColor" size={16}/></div>
    </div>
    <h2>{t.noCommands}</h2><p>{t.emptyHint}</p>
    <div className="empty-actions">
      <button className="secondary" onClick={onImport}>{t.import}</button>
      <button className="primary" onClick={() => onEdit()}><Plus size={16}/>{t.add}</button>
    </div>
  </section>;
}

export function CommandList(props: Props) {
  const {t, title, visible, action, onEdit, onDelete, onLogs, search, query, changeQuery} = props;
  return <main>
    <header className="toolbar" data-tauri-drag-region>
      <h1 title={title}>{title}</h1>
      <div className="spacer" data-tauri-drag-region/>
      <div className="search">
        <Search size={16}/>
        <input type="search" ref={search} placeholder={t.search} aria-label={t.search} value={query}
          autoComplete="off" spellCheck={false} onChange={e => changeQuery(e.target.value)}
          onKeyDown={e => { if (e.key === "Escape") { changeQuery(""); search.current?.blur(); } }}/>
        {query ? <button aria-label={t.clearSearch} className="icon" onClick={() => changeQuery("")}><X size={14}/></button>
          : <kbd>{navigator.platform.includes("Mac") ? "⌘ F" : "Ctrl F"}</kbd>}
      </div>
      <button className="primary" onClick={() => onEdit()} title={t.add}><Plus size={17}/>{t.add}</button>
    </header>
    {visible.length ? <>
      <div className="columns" aria-hidden="true"><span>{t.command}</span><span>{t.category}</span><span>{t.actions}</span></div>
      <ul className="commands">
        {visible.map(config => {
          const controls = action(config);
          const locked = !!controls.task || controls.busy;
          return <li key={config.id}>
            <div className="command">
              <RunButton {...controls}/>
              <div className="summary">
                <div className="command-name">
                  <strong className="ellipsis" title={config.name}>{config.name}</strong>
                  <Flags config={config} t={t}/>
                  {controls.task && <span className="status">{controls.task.stopping ? t.stopping : t.running}</span>}
                </div>
                <code className="ellipsis" title={config.command}>{config.command.replace(/\n/g, " ↵ ")}</code>
              </div>
            </div>
            <span className="group" title={config.category}><FolderClosed size={15}/>
              <span className="ellipsis">{config.category}</span>
            </span>
            <div className="tools">
              <button className="icon" title={t.logs} aria-label={t.logs} onClick={() => onLogs(config.id)}><ScrollText/></button>
              <button className="icon" disabled={locked} title={locked ? t.stopToEdit : t.edit}
                aria-label={t.edit} onClick={() => onEdit(config)}><Pencil/></button>
              <button className="icon remove" disabled={locked} title={locked ? t.stopToEdit : t.delete}
                aria-label={t.delete} onClick={() => onDelete(config)}><Trash2/></button>
            </div>
          </li>;
        })}
      </ul>
    </> : <Empty {...props}/>}
  </main>;
}
