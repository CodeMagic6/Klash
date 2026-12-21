import { useCallback, useEffect, useRef, useState } from "react";
import Dashboard from "./components/Dashboard";
import LogPage from "./components/LogPage";
import ProfilePage from "./components/ProfilePage";
import ProxyPage from "./components/ProxyPage";
import SettingsPage from "./components/SettingsPage";
import Sidebar from "./components/Sidebar";
import { Badge } from "./components/ui";
import { api, inTauri } from "./lib/api";
import type { ProxiesResponse, Settings, Snapshot, Traffic } from "./lib/types";

const EMPTY_TRAFFIC: Traffic = { up: 0, down: 0, totalUp: 0, totalDown: 0, connections: 0 };

const PAGE_META: Record<string, { title: string; sub: string }> = {
  dashboard: { title: "仪表盘", sub: "连接状态与实时流量" },
  proxy: { title: "代理", sub: "代理组与节点延迟" },
  profiles: { title: "配置", sub: "订阅、本地配置与云端节点更新" },
  logs: { title: "日志", sub: "内核实时输出" },
  settings: { title: "设置", sub: "端口、TUN 模块与浏览器" },
};

type Toast = { id: number; text: string; tone: "ok" | "bad" | "warn" | "info" };

export default function App() {
  const [page, setPage] = useState("dashboard");
  const [snapshot, setSnapshot] = useState<Snapshot | null>(null);
  const [traffic, setTraffic] = useState<Traffic>(EMPTY_TRAFFIC);
  const [proxies, setProxies] = useState<ProxiesResponse | null>(null);
  const [busy, setBusy] = useState(false);
  const [loadingProxies, setLoadingProxies] = useState(false);
  const [upHistory, setUpHistory] = useState<number[]>([]);
  const [downHistory, setDownHistory] = useState<number[]>([]);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastId = useRef(0);

  const toast = useCallback((text: string, tone: Toast["tone"] = "info") => {
    const id = ++toastId.current;
    setToasts((t) => [...t, { id, text, tone }]);
    setTimeout(() => setToasts((t) => t.filter((x) => x.id !== id)), 4200);
  }, []);

  const refresh = useCallback(async () => {
    try {
      setSnapshot(await api.snapshot());
    } catch (e) {
      toast(String(e), "bad");
    }
  }, [toast]);

  useEffect(() => {
    void refresh();
    const id = setInterval(() => void refresh(), 2000);
    return () => clearInterval(id);
  }, [refresh]);

  useEffect(() => {
    let alive = true;
    const tick = async () => {
      try {
        const t = await api.traffic();
        if (!alive) return;
        setTraffic(t);
        setUpHistory((h) => [...h.slice(-39), t.up]);
        setDownHistory((h) => [...h.slice(-39), t.down]);
      } catch {
        /* 忽略轮询错误 */
      }
    };
    void tick();
    const id = setInterval(() => void tick(), 1000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, []);

  const running = snapshot?.running ?? false;
  const activeProfile = snapshot?.profile ?? "";

  // IP 池被自动切换时给出提示
  const prevPool = useRef<number | null | undefined>(undefined);
  useEffect(() => {
    if (!snapshot) return;
    const current = snapshot.currentPool ?? null;
    if (
      prevPool.current !== undefined &&
      current !== null &&
      prevPool.current !== current
    ) {
      const label =
        snapshot.pools.find((p) => p.index === current)?.label ?? `IP${current}`;
      toast(`当前 IP 池已切换为 ${label}`, "ok");
    }
    prevPool.current = current;
  }, [snapshot, toast]);

  useEffect(() => {
    if (!running) {
      setProxies(null);
      return;
    }
    let alive = true;
    const load = async () => {
      setLoadingProxies(true);
      try {
        const p = await api.proxies();
        if (alive) setProxies(p);
      } catch {
        /* 内核可能正在重启 */
      } finally {
        if (alive) setLoadingProxies(false);
      }
    };
    void load();
    const id = setInterval(() => void load(), 6000);
    return () => {
      alive = false;
      clearInterval(id);
    };
  }, [running, activeProfile]);

  const wrap = useCallback(
    async (fn: () => Promise<unknown>, success?: string) => {
      setBusy(true);
      try {
        await fn();
        await refresh();
        if (success) toast(success, "ok");
      } catch (e) {
        toast(String(e).replace(/\n/g, " ").slice(0, 320), "bad");
      } finally {
        setBusy(false);
      }
    },
    [refresh, toast]
  );

  const startMode = useCallback(
    async (mode: "proxy" | "tun") => {
      if (snapshot?.running && snapshot.mode === mode) return;
      if (mode === "tun" && !snapshot?.elevated) {
        toast("TUN 模式需要管理员权限，已请求提权，重启后会自动开启 TUN", "warn");
        try {
          await api.relaunchElevated("tun");
        } catch (e) {
          toast(String(e), "bad");
        }
        return;
      }
      const wasRunning = snapshot?.running;
      await wrap(async () => {
        if (wasRunning) await api.stop();
        await api.start(mode);
      }, mode === "tun" ? "TUN 模式已启动，全部流量已接管" : "系统代理已启动");
    },
    [snapshot, toast, wrap]
  );

  const onDelay = useCallback(
    async (name: string) => {
      const delay = await api.delay(name);
      try {
        setProxies(await api.proxies());
      } catch {
        /* ignore */
      }
      return delay;
    },
    []
  );

  const onSelect = useCallback(
    async (group: string, name: string) => {
      try {
        await api.select(group, name);
        setProxies(await api.proxies());
      } catch (e) {
        toast(String(e), "bad");
      }
    },
    [toast]
  );

  // 全部池测速：耗时较长，单独管理 busy 以便用后端返回的一句话总结 toast
  const onTestAll = useCallback(async () => {
    setBusy(true);
    try {
      const summary = await api.testAllPools();
      await refresh();
      toast(summary, "ok");
    } catch (e) {
      toast(String(e).replace(/\n/g, " ").slice(0, 320), "bad");
    } finally {
      setBusy(false);
    }
  }, [refresh, toast]);

  if (!snapshot) {
    return (
      <div className="boot">
        <div className="brand-mark">K</div>
        <p>正在加载 Klash...</p>
      </div>
    );
  }

  const meta = PAGE_META[page];
  const tone = !snapshot.running ? "muted" : snapshot.mode === "tun" ? "accent" : "ok";
  const statusText = !snapshot.running
    ? "未连接"
    : snapshot.mode === "tun"
    ? "TUN 模式运行中"
    : snapshot.mode === "proxy"
    ? "系统代理运行中"
    : "启动中...";

  return (
    <div className="app">
      <Sidebar page={page} onNavigate={setPage} mode={snapshot.mode} version={snapshot.appVersion} />

      <main className="main">
        <header className="topbar">
          <div className="page-title">
            <h1>{meta.title}</h1>
            <p>{meta.sub}</p>
          </div>
          <div className="topbar-right">
            {!inTauri && <Badge tone="warn">浏览器预览模式</Badge>}
            {!snapshot.coreFound && <Badge tone="bad">未找到内核</Badge>}
            {!snapshot.elevated && <Badge tone="warn">普通权限</Badge>}
            <div className={`status-pill ${tone}`}>
              <i />
              {statusText}
            </div>
            <button
              className="btn small"
              disabled={busy}
              onClick={() => (snapshot.running ? void wrap(() => api.stop(), "已断开连接") : void startMode("proxy"))}
            >
              {snapshot.running ? "断开" : "连接"}
            </button>
          </div>
        </header>

        <div className="content">
          {page === "dashboard" && (
            <Dashboard
              snapshot={snapshot}
              traffic={traffic}
              upHistory={upHistory}
              downHistory={downHistory}
              busy={busy}
              onStart={startMode}
              onStop={() => void wrap(() => api.stop(), "已断开连接")}
              onOpenBrowser={() => void wrap(() => api.openBrowser())}
              onNavigate={setPage}
            />
          )}

          {page === "proxy" && (
            <ProxyPage
              snapshot={snapshot}
              proxies={proxies}
              loading={loadingProxies}
              onSelect={(g, n) => void onSelect(g, n)}
              onDelay={onDelay}
              onSetMode={(m) => void wrap(() => api.setClashMode(m))}
              onRefresh={() => void wrap(async () => setProxies(await api.proxies()))}
            />
          )}

          {page === "profiles" && (
            <ProfilePage
              snapshot={snapshot}
              busy={busy}
              onUse={(name) => void wrap(() => api.useProfile(name), `已切换到 ${name}`)}
              onUpdate={(name) => void wrap(() => api.updateProfile(name), `${name} 已更新`)}
              onDelete={(name) => void wrap(() => api.deleteProfile(name), `${name} 已删除`)}
              onCloudUpdate={(i) => void wrap(() => api.cloudUpdate(i), `IP${i} 配置已更新`)}
              onImport={(url, name) =>
                void wrap(() => api.importUrl(url, name || undefined), "订阅已导入")
              }
              onProbe={() => void wrap(() => api.probePool(), "探测通过：当前池连接正常")}
              onFailoverNow={() => void wrap(() => api.autoFailover(), "已切换到可用的 IP 池")}
              onToggleFailover={(v) =>
                void wrap(
                  () => api.saveSettings({ ...snapshot.settings, autoFailover: v }),
                  v ? "已开启自动换池" : "已关闭自动换池"
                )
              }
              onSaveSources={(sources) =>
                void wrap(() => api.saveSources(sources), "源配置已保存")
              }
              onTestAll={() => void onTestAll()}
            />
          )}

          {page === "logs" && (
            <LogPage logTail={snapshot.logTail} onClear={() => void wrap(() => api.clearLog())} />
          )}

          {page === "settings" && (
            <SettingsPage
              snapshot={snapshot}
              busy={busy}
              onSave={(s: Settings) => void wrap(() => api.saveSettings(s), "设置已保存")}
              onRelaunch={() => void wrap(() => api.relaunchElevated())}
              onOpenUrl={(u) => void wrap(() => api.openUrl(u))}
            />
          )}
        </div>
      </main>

      <div className="toasts">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.tone}`}>
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}
