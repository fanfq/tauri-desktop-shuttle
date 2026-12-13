import { Activity, ArrowDownToLine, ArrowUpFromLine, CircleHelp, Folder, FolderOpen, LayoutGrid, Power } from "lucide-react";
import { Switch } from "./Controls";
import type { Strings } from "./strings";

export type Filter = "all" | "running" | { category: string };

interface Props {
  t: Strings;
  filter: Filter;
  choose: (filter: Filter) => void;
  categories: [string, number][];
  count: number;
  running: number;
  version: string;
  login: boolean;
  loginBusy: boolean;
  fileBusy: boolean;
  changeLogin: (value: boolean) => void;
  onImport: () => void;
  onExport: () => void;
  onAbout: () => void;
}

export function Navigation({t, filter, choose, categories, count, running, version,
  login, loginBusy, fileBusy, changeLogin, onImport, onExport, onAbout}: Props) {
  return <aside>
    <div className="brand" data-tauri-drag-region><img src="/shuttle.png" alt=""/>Shuttle</div>
    <nav>
      <button aria-label={t.all} aria-pressed={filter === "all"} onClick={() => choose("all")}>
        <LayoutGrid/>{t.all}<span className="count">{count}</span>
      </button>
      <button aria-label={t.running} aria-pressed={filter === "running"} onClick={() => choose("running")}>
        <Activity/>{t.running}<span className={running ? "count live" : "count"}>{running}</span>
      </button>
    </nav>
    {categories.length > 0 && <h3>{t.categories}</h3>}
    <nav className="folders">
      {categories.map(([category, total]) => {
        const selected = typeof filter === "object" && filter.category === category;
        return <button key={category} aria-label={category} title={category} aria-pressed={selected}
          onClick={() => choose({category})}>
          {selected ? <FolderOpen/> : <Folder/>}
          <span className="ellipsis">{category}</span><span className="count">{total}</span>
        </button>;
      })}
    </nav>
    <div className="utilities">
      <div className="login"><Power size={16}/>{t.login}
        <Switch label={t.login} checked={login} disabled={loginBusy} onChange={changeLogin}/>
      </div>
      <div className="file-actions">
        <button onClick={onImport} disabled={fileBusy || running > 0} title={running ? t.noChanges : t.import}>
          <ArrowDownToLine size={15}/>{t.import}
        </button>
        <button onClick={onExport} disabled={fileBusy}><ArrowUpFromLine size={15}/>{t.export}</button>
      </div>
      <div className="version"><span>v{version}</span>
        <button className="icon" title={t.about} aria-label={t.about} onClick={onAbout}><CircleHelp size={17}/></button>
      </div>
    </div>
  </aside>;
}
