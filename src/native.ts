import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";

/** 和旧版导出 JSON 一致。运行状态和会话日志不写入配置。 */
export interface Config {
  id: string;
  name: string;
  command: string;
  category: string;
  runAtLogin: boolean;
  runInTerminal: boolean;
}
export interface Snapshot {
  configs: Config[];
  version: string;
  loginEnabled: boolean;
  zh: boolean;
  warnings: string[];
}
export interface Task { id: string; name: string; stopping: boolean }
export interface Finished { id: string; name: string; stopped: boolean; code: number | null; detail: string }
export interface LogEntry { timestamp: number; stream: "stdout" | "stderr" | "system"; message: string }

export const native = {
  snapshot: () => invoke<Snapshot>("snapshot"),
  save: (configs: Config[], imported: boolean) => invoke<void>("save_configs", { configs, imported }),
  pickImport: () => invoke<Config[] | null>("import_configs"),
  exportAll: () => invoke<boolean>("export_configs"),
  about: () => invoke<void>("open_about"),
  login: (enabled: boolean) => invoke<boolean>("set_login", { enabled }),
  start: (id: string) => invoke<void>("run_command", { id }),
  stop: (id: string) => invoke<void>("stop_command", { id }),
  tasks: () => invoke<Task[]>("running_tasks"),
  logs: (id: string) => invoke<LogEntry[]>("command_logs", { id }),
  clear: (id: string) => invoke<void>("clear_logs", { id }),
};

/** 处理 StrictMode 重挂载及异步 listen 尚未返回时页面已关闭的情况。 */
export function subscribe<T>(event: string, onData: (value: T) => void,
  onError: (reason: unknown) => void, ready?: () => void) {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  listen<T>(event, ({ payload }) => { if (!disposed) onData(payload); })
    .then(remove => {
      if (disposed) remove();
      else { unlisten = remove; ready?.(); }
    })
    .catch(reason => { if (!disposed) onError(reason); });
  return () => { disposed = true; unlisten?.(); };
}

/** 先订阅再取快照，避免首次查询期间漏掉进程结束事件。高频输出只排队一次刷新。 */
export function useLiveList<T>(event: string, read: () => Promise<T[]>,
  onError: (error: unknown) => void, id?: string) {
  const [items, setItems] = useState<T[]>([]);
  useEffect(() => {
    let closed = false;
    let reading = false;
    let dirty = false;
    const refresh = async () => {
      if (reading) { dirty = true; return; }
      reading = true;
      do {
        dirty = false;
        try {
          const result = await read();
          if (!closed) setItems(result);
        } catch (error) {
          if (!closed) onError(error);
        }
      } while (!closed && dirty);
      reading = false;
    };
    const remove = subscribe<string>(event, source => {
      if (id === undefined || id === source) void refresh();
    }, onError, refresh);
    window.addEventListener("focus", refresh);
    return () => {
      closed = true;
      remove();
      window.removeEventListener("focus", refresh);
    };
  }, [event, read, onError, id]);
  return items;
}
