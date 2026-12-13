import { useCallback, useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { AlertCircle, CheckCircle2, LoaderCircle, X } from "lucide-react";
import { CommandList } from "./CommandList";
import { Dialogs, type Panel } from "./Dialogs";
import { LogView } from "./LogView";
import { Navigation, type Filter } from "./Navigation";
import { native, subscribe, useLiveList, type Config, type Finished, type Snapshot } from "./native";
import { translate } from "./strings";
import "./App.css";

function App() {
  const [data, setData] = useState<Snapshot>();
  const [failure, setFailure] = useState("");
  const [attempt, setAttempt] = useState(0);
  const t = translate(navigator.language.startsWith("zh"));
  useEffect(() => {
    if (!isTauri()) { setFailure(t.desktopOnly); return; }
    let active = true;
    native.snapshot().then(value => {
      if (active) setData(value);
    }).catch(reason => { if (active) setFailure(String(reason)); });
    return () => { active = false; };
  }, [attempt, t]);

  if (!data) return <div className="loading" data-tauri-drag-region>
    {failure ? <>
      <AlertCircle size={28}/><h2>{t.loadError}</h2><p>{failure}</p>
      {isTauri() && <button className="secondary" onClick={() => {setFailure(""); setAttempt(a => a + 1);}}>{t.retry}</button>}
    </> : <LoaderCircle className="spin"/>}
  </div>;
  return <Workspace initial={data}/>;
}

function Workspace({initial}: {initial: Snapshot}) {
  const t = translate(initial.zh);
  const [configs, setConfigs] = useState(initial.configs);
  const [login, setLogin] = useState(initial.loginEnabled);
  const [loginBusy, setLoginBusy] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const [query, setQuery] = useState("");
  const [logId, setLogId] = useState<string>();
  const [panel, setPanel] = useState<Panel>();
  const [saving, setSaving] = useState(false);
  const [dialogError, setDialogError] = useState("");
  const [fileBusy, setFileBusy] = useState(false);
  const [pending, setPending] = useState<string[]>([]);
  const [notice, setNotice] = useState<{message: string; error?: boolean}>();
  const search = useRef<HTMLInputElement>(null);
  const onError = useCallback((reason: unknown) => {
    setNotice({message:t.error + " · " + String(reason), error:true});
  }, [t]);
  const tasks = useLiveList("running-changed", native.tasks, onError);
  const active = new Map(tasks.map(task => [task.id, task]));
  const counts = new Map<string, number>();
  for (const config of configs) counts.set(config.category, (counts.get(config.category) ?? 0) + 1);
  const categories = [...counts].sort(([a], [b]) => a.localeCompare(b, undefined, {sensitivity:"base"}));
  const logs = configs.find(c => c.id === logId);
  const category = typeof filter === "object" ? filter.category : undefined;
  const text = query.trim().toLowerCase();
  const visible = configs.filter(c => (filter !== "running" || active.has(c.id))
    && (!category || category === c.category)
    && (!text || [c.name, c.category, c.command].some(value => value.toLowerCase().includes(text))));

  useEffect(() => {
    document.documentElement.lang = initial.zh ? "zh-CN" : "en";
    if (initial.warnings.length) onError(initial.warnings.join("\n"));
    const startup = subscribe<string>("startup-error", onError, onError);
    const finish = subscribe<Finished>("task-finished", result => {
      const failed = !result.stopped && result.code !== 0;
      const label = result.stopped ? t.stopped : failed ? t.failed : t.completed;
      const detail = !result.stopped && result.detail.trim() ? "\n" + result.detail.trim() : "";
      setNotice({message:label + " · " + result.name + detail, error:failed});
    }, onError);
    return () => { startup(); finish(); };
  }, [initial, t, onError]);

  useEffect(() => {
    if (!notice) return;
    const timer = setTimeout(() => setNotice(undefined), notice.error ? 6500 : 3200);
    return () => clearTimeout(timer);
  }, [notice]);

  function choose(value: Filter) {
    setFilter(value);
    setQuery("");
    setLogId(undefined);
  }

  const edit = useCallback((config?: Config) => {
    setDialogError("");
    setPanel({kind:"edit", config, category:category ?? "General"});
  }, [category]);

  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (panel || fileBusy || event.isComposing || event.repeat) return;
      if (event.key === "Escape" && logId) setLogId(undefined);
      if (!event.metaKey && !event.ctrlKey) return;
      if (event.key.toLowerCase() === "n") { event.preventDefault(); edit(); }
      if (event.key.toLowerCase() === "f" && !logId) {
        event.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
    }
    window.addEventListener("keydown", shortcut);
    return () => window.removeEventListener("keydown", shortcut);
  }, [panel, edit, logId, fileBusy]);

  async function toggleLogin(enabled: boolean) {
    setLoginBusy(true);
    try {
      const actual = await native.login(enabled);
      setLogin(actual);
      setNotice({message: actual ? t.enabled : t.disabled});
    } catch (error) { onError(error); }
    finally { setLoginBusy(false); }
  }

  async function transfer(importing: boolean) {
    if (fileBusy || (importing && tasks.length)) return;
    setFileBusy(true);
    try {
      if (importing) {
        const selected = await native.pickImport();
        if (selected) { setDialogError(""); setPanel({kind:"import", configs:selected}); }
      } else if (await native.exportAll()) setNotice({message:t.exported});
    } catch (error) { onError(error); }
    finally { setFileBusy(false); }
  }

  // 所有写操作先等原生层校验并原子写入。出错时保持编辑器、原列表和筛选不变。
  async function commit(editor?: Config) {
    if (saving || !panel) return;
    let next: Config[];
    if (panel.kind === "import") next = panel.configs;
    else if (panel.kind === "delete") next = configs.filter(c => c.id !== panel.config.id);
    else if (editor) next = panel.config
      ? configs.map(c => c.id === editor.id ? editor : c) : [...configs, editor];
    else return;
    setSaving(true);
    setDialogError("");
    try {
      await native.save(next, panel.kind === "import");
      setConfigs(next);
      if (panel.kind === "import") {
        choose("all");
        setNotice({message:t.imported});
      } else if (editor) {
        choose(category ? {category:editor.category} : "all");
      } else if (category && !next.some(c => c.category === category)) choose("all");
      setPanel(undefined);
    } catch (error) { setDialogError(t.error + " · " + String(error)); }
    finally { setSaving(false); }
  }

  function action(config: Config) {
    const task = active.get(config.id);
    const busy = pending.includes(config.id);
    async function onRun() {
      if (busy || task?.stopping) return;
      setPending(current => [...current, config.id]);
      try {
        if (task) await native.stop(config.id);
        else {
          await native.start(config.id);
          if (config.runInTerminal) setNotice({message:t.terminalOpened});
        }
      } catch (error) { onError(error); }
      finally { setPending(current => current.filter(id => id !== config.id)); }
    }
    return {config, task, busy, t, onRun};
  }

  return <div className="workspace">
    <div className="titlebar" data-tauri-drag-region/>
    <Navigation t={t} filter={filter} choose={choose} categories={categories} count={configs.length}
      running={tasks.length} version={initial.version} login={login} loginBusy={loginBusy} fileBusy={fileBusy}
      changeLogin={toggleLogin} onImport={() => transfer(true)} onExport={() => transfer(false)}
      onAbout={() => native.about().catch(onError)}/>
    {logs ? <LogView key={logs.id} {...action(logs)} back={() => setLogId(undefined)} onError={onError}/>
      : <CommandList t={t} title={category ?? (filter === "running" ? t.running : t.all)} visible={visible}
          running={filter === "running"} query={query} changeQuery={setQuery} search={search} action={action}
          onEdit={edit} onDelete={config => {setDialogError(""); setPanel({kind:"delete", config});}}
          onLogs={setLogId} onImport={() => transfer(true)} showAll={() => choose("all")}/>}
    {panel && <Dialogs t={t} panel={panel} categories={categories.map(([name]) => name)}
      loginEnabled={login} saving={saving} error={dialogError} close={() => setPanel(undefined)} submit={commit}/>}
    {notice && <div className="toast" role={notice.error ? "alert" : "status"}>
      {notice.error ? <AlertCircle size={17}/> : <CheckCircle2 size={17}/>}
      <span>{notice.message}</span>
      <button className="icon" aria-label={t.close} onClick={() => setNotice(undefined)}><X size={15}/></button>
    </div>}
  </div>;
}

export default App;
