import { expect, test, type Page } from "@playwright/test";

// 只在浏览器测试中替代桌面 IPC，测试数据和命令不会进入应用构建或访问真实用户目录。
async function launch(page: Page, options = { zh: false, empty: false }) {
  await page.addInitScript(({ zh, empty }) => {
    const sample = (id: string, name: string, category: string, command: string,
      runAtLogin = false, runInTerminal = false) => ({ id, name, category, command, runAtLogin, runInTerminal });
    let configs = empty ? [] : [
      sample("web", "Web Client", "Development", "cd ~/Projects/shuttle && npm run dev", true),
      sample("redis", "Redis", "Local services", "redis-server /opt/homebrew/etc/redis.conf"),
      sample("ssh", "Staging SSH", "Servers", "ssh deploy@staging.local", false, true),
      sample("docs", "Docs Preview", "Development", "pnpm docs:dev"),
    ];
    let running: {id:string; name:string; stopping:boolean}[] = [];
    const logs: Record<string, unknown[]> = {};
    const listeners = new Map<number, (event: unknown) => void>();
    const events = new Map<number, string>();
    const emit = (event: string, payload: unknown) => {
      for (const [id, name] of events) if (name === event) listeners.get(id)?.({event, payload, id});
    };
    let key = 0;
    const calls: string[] = [];
    const bridge = {
      transformCallback(cb: (event: unknown) => void) { listeners.set(++key, cb); return key; },
      unregisterListener(_: string, id: number) { listeners.delete(id); },
      async invoke(cmd: string, args: any) {
        calls.push(cmd);
        switch(cmd) {
          case "plugin:event|listen": events.set(args.handler, args.event); return args.handler;
          case "plugin:event|unlisten": events.delete(args.eventId); return;
          case "snapshot": return { configs, zh, version:"2.3.4", loginEnabled:false, warnings:[] };
          case "set_login": return args.enabled;
          case "running_tasks": return running;
          case "save_configs": configs = args.configs; return;
          case "run_command": {
            const config = configs.find(c => c.id === args.id)!;
            if (!config.runInTerminal) {
              running = [...running, {id:args.id, name:config.name, stopping:false}];
              logs[args.id] = [{ timestamp:Date.now(), stream:"stdout", message:"ready to accept connections" }];
              emit("running-changed", null);
              emit("logs-changed", args.id);
            }
            return;
          }
          case "stop_command":
            running = running.filter(t => t.id !== args.id);
            emit("running-changed", null);
            return;
          case "command_logs": return logs[args.id] ?? [];
          case "clear_logs": logs[args.id] = []; emit("logs-changed", args.id); return;
          case "import_configs": return [sample("a", "New server", "General", "printf hello", true)];
          case "export_configs": return true;
          case "open_about": return;
          default: throw new Error("Unhandled IPC " + cmd);
        }
      },
    };
    Object.assign(window, { isTauri: true, __TAURI_INTERNALS__:bridge, __TAURI_EVENT_PLUGIN_INTERNALS__:bridge, calls });
  }, options);
  await page.goto("/");
}

const button = (page: Page, name: string) => page.getByRole("button", {name, exact:true});

test("adding in a category, editing and confirming deletion", async ({page}) => {
  await launch(page);
  await expect(page.getByText("v2.3.4")).toBeVisible();
  await button(page,"Development").click();
  await expect(page.getByText("Redis")).toHaveCount(0);
  await button(page,"New command").click();
  const dialog = page.getByRole("dialog");
  await expect(dialog.getByLabel("Category")).toHaveValue("Development");
  await expect(button(page,"Save")).toBeDisabled();
  await dialog.getByLabel("Name").fill("Build");
  await dialog.getByRole("textbox", {name:"Command", exact:true}).fill("echo 1\necho 2");
  await dialog.getByRole("switch",{name:"Run after login"}).click();
  await button(page,"Save").click();
  const row = page.getByRole("listitem").filter({hasText:"Build"});
  await row.getByRole("button", {name:"Edit"}).click();
  await expect(dialog.getByRole("textbox", {name:"Command", exact:true})).toHaveValue("echo 1\necho 2");
  await expect(dialog.getByRole("switch",{name:"Run after login"})).toBeChecked();
  await dialog.getByLabel("Name").fill("Build app");
  await button(page,"Save").click();
  await row.getByRole("button", {name:"Delete"}).click();
  await button(page,"Cancel").click();
  await expect(page.getByText("Build app")).toBeVisible();
  await row.getByRole("button", {name:"Delete"}).click();
  await dialog.getByRole("button",{name:"Delete"}).click();
  await expect(row).toHaveCount(0);
});

test("background state, log streaming, clearing and stop work from both views", async ({page}) => {
  await launch(page);
  await button(page,"Logs").nth(1).click();
  await button(page,"Run").click();
  await expect(page.getByText("ready to accept connections")).toBeVisible();
  await button(page,"Clear logs").click();
  await expect(page.getByText("No logs yet")).toBeVisible();
  await button(page,"Running").click();
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await expect(button(page,"Delete")).toBeDisabled();
  await button(page,"Stop").click();
  await expect(page.getByText("No commands running")).toBeVisible();
  await button(page,"All commands").click();
  await button(page,"Run").nth(2).click();
  await expect(button(page,"Stop")).toHaveCount(0);
});

test("import requires explicit replacement and does not execute commands", async ({page}) => {
  await launch(page);
  await button(page,"Import").click();
  await expect(page.getByRole("dialog")).toContainText("New server");
  await button(page,"Cancel").click();
  await expect(page.getByText("Redis", {exact:true})).toBeVisible();
  await button(page,"Import").click();
  await button(page,"Replace all").click();
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await expect(page.getByText("New server")).toBeVisible();
  await button(page,"Export").click();
  await expect(page.getByText("Commands exported")).toBeVisible();
  await button(page,"About Shuttle").click();
  const calls = await page.evaluate(() => (window as any).calls);
  expect(calls).toContain("open_about");
  expect(calls).not.toContain("run_command");
});

test("Chinese minimum-size window, filtering, login, and dark appearance", async ({page}) => {
  await page.setViewportSize({width:860,height:560});
  await page.emulateMedia({colorScheme:"dark"});
  await launch(page,{zh:true,empty:false});
  await page.getByRole("searchbox").fill("redis");
  await expect(page.getByRole("listitem")).toHaveCount(1);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listitem")).toHaveCount(4);
  const login = page.getByRole("switch",{name:"开机自启动"});
  await login.click();
  await expect(login).toBeChecked();
  await button(page,"新增命令").click();
  await expect(button(page,"保存")).toBeInViewport();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(860);
});

test("empty state has a working entry point and Escape dismisses the editor", async ({page}) => {
  await launch(page,{zh:false,empty:true});
  await expect(page.getByText("No commands yet")).toBeVisible();
  await button(page,"New command").first().click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("list layout, keyboard search and switching views", async ({page}, info) => {
  await launch(page, {zh:true,empty:false});
  await button(page,"运行").nth(1).click();
  await expect(button(page,"停止")).toHaveCount(1);
  await page.mouse.move(0,0);
  await page.getByRole("button",{name:"停止"}).evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
  await page.screenshot({path:info.outputPath("commands.png")});
  await page.keyboard.press("Control+f");
  await expect(page.getByRole("searchbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await button(page,"日志").nth(1).click();
  await expect(page.getByText("ready to accept connections")).toBeVisible();
  await page.screenshot({path:info.outputPath("logs.png")});
  await button(page,"停止").click();
  await button(page,"返回").click();
  await button(page,"编辑").first().click();
  await expect(page.getByRole("dialog")).toBeVisible();
  await page.screenshot({path:info.outputPath("editor.png")});
});
