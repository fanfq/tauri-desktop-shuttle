import { useEffect, useRef, useState, type ReactNode } from "react";
import { FileJson, Power, SquareTerminal, Trash2, X } from "lucide-react";
import { Flags, Switch } from "./Controls";
import type { Config } from "./native";
import type { Strings } from "./strings";

export type Panel =
  | { kind: "edit"; config?: Config; category: string }
  | { kind: "delete"; config: Config }
  | { kind: "import"; configs: Config[] };

interface Props {
  t: Strings;
  panel: Panel;
  categories: string[];
  loginEnabled: boolean;
  saving: boolean;
  error: string;
  close: () => void;
  submit: (editor?: Config) => void;
}

function Option({label, hint, icon, checked, onChange}: {
  label: string; hint: string; icon: ReactNode; checked: boolean; onChange: (value: boolean) => void;
}) {
  return <div className="option">{icon}<div><strong>{label}</strong><p>{hint}</p></div>
    <Switch label={label} checked={checked} onChange={onChange}/>
  </div>;
}

/** 使用原生 dialog 限制焦点范围，表单只编辑副本，写入成功后再关闭。 */
export function Dialogs({t, panel, categories, loginEnabled, saving, error, close, submit}: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [draft, setDraft] = useState<Config>(() => panel.kind === "edit" && panel.config
    ? { ...panel.config }
    : { id: crypto.randomUUID(), name: "", command: "", category: panel.kind === "edit" ? panel.category : "",
        runAtLogin: false, runInTerminal: false });
  const title = panel.kind === "delete" ? t.deleteTitle : panel.kind === "import" ? t.importTitle :
    panel.config ? t.editTitle : t.add;
  const action = panel.kind === "delete" ? t.delete : panel.kind === "import" ? t.replace : t.save;
  const valid = panel.kind !== "edit" || (!!draft.name.trim() && !!draft.command.trim());
  useEffect(() => {
    const el = dialog.current!;
    el.showModal();
    el.querySelector<HTMLElement>("[data-initial]")?.focus();
    return () => el.close();
  }, []);

  return <dialog ref={dialog} className={"dialog " + panel.kind} aria-labelledby="dialog-title"
    onCancel={event => { event.preventDefault(); if (!saving) close(); }}>
    <form onSubmit={event => {
      event.preventDefault();
      if (!valid || saving) return;
      submit(panel.kind === "edit" ? { ...draft, name:draft.name.trim(), command:draft.command.trim(),
        category:draft.category.trim() || "General" } : undefined);
    }} onKeyDown={event => {
      if (panel.kind === "edit" && (event.metaKey || event.ctrlKey) && event.key === "Enter" && !event.nativeEvent.isComposing) {
        event.preventDefault();
        event.currentTarget.requestSubmit();
      }
    }}>
      <header>
        {panel.kind === "delete" && <Trash2 size={19} className="danger-text"/>}
        {panel.kind === "import" && <FileJson size={20}/>}
        <h2 id="dialog-title">{title}</h2>
        <button type="button" className="icon" aria-label={t.close} disabled={saving} onClick={close}><X size={18}/></button>
      </header>
      <section className="dialog-body">
        {panel.kind === "edit" && <>
          <div className="fields">
            <label>{t.name}
              <input data-initial required value={draft.name} placeholder={t.nameHint} autoComplete="off"
                onChange={e => setDraft({...draft, name:e.target.value})}/>
            </label>
            <label>{t.category}
              <input list="categories" value={draft.category} autoComplete="off" placeholder="General"
                onChange={e => setDraft({...draft, category:e.target.value})}/>
              <datalist id="categories">{categories.map(c => <option key={c} value={c}/>)}</datalist>
            </label>
          </div>
          <label>{t.command}
            <textarea rows={6} spellCheck={false} required autoCapitalize="off" autoCorrect="off"
              value={draft.command} onChange={e => setDraft({...draft, command:e.target.value})}
              placeholder="ssh user@example.com"/>
          </label>
          <Option icon={<Power size={17}/>} label={t.runAtLogin} hint={loginEnabled ? t.loginHint : t.loginOff}
            checked={draft.runAtLogin} onChange={runAtLogin => setDraft({...draft, runAtLogin})}/>
          <Option icon={<SquareTerminal size={18}/>} label={t.terminal} hint={t.terminalHint}
            checked={draft.runInTerminal} onChange={runInTerminal => setDraft({...draft, runInTerminal})}/>
        </>}
        {panel.kind === "delete" && <>
          <strong className="delete-name">{panel.config.name}</strong><p>{t.deleteHint}</p>
        </>}
        {panel.kind === "import" && <>
          <p>{panel.configs.length ? t.replaceHint : t.emptyImport}</p>
          {panel.configs.map(config => <div className="import-item" key={config.id}>
            <div><strong>{config.name}</strong><Flags config={config} t={t}/></div>
            {config.runAtLogin && <span>{t.runAtLogin}</span>}
            <code>{config.command}</code>
          </div>)}
        </>}
      </section>
      {error && <p role="alert" className="dialog-error">{error}</p>}
      <footer>
        <button type="button" data-initial className="secondary" onClick={close} disabled={saving}>{t.cancel}</button>
        <button type="submit" className={panel.kind === "delete" ? "danger" : "primary"}
          disabled={!valid || saving}>{action}</button>
      </footer>
    </form>
  </dialog>;
}
