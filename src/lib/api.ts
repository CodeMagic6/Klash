import { invoke } from "@tauri-apps/api/core";
import type { ProxiesResponse, Settings, Snapshot, Sources, Traffic } from "./types";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const mockSources: Sources = {
  mirrors: [
    { url: "https://gitlab.com/free9999/ipupdate/-/raw/master", enabled: true },
    { url: "https://www.67867867.xyz/Alvin9999/PAC/refs/heads/master", enabled: true },
  ],
  pools: [1, 2, 3, 4, 5, 6].map((index) => ({
    index,
    label: `IP${index}`,
    path: "/backup/img/1/2/ipp/clash.meta2/{index}/config.yaml",
    enabled: true,
  })),
};

/** 浏览器预览用的假数据（不在 Tauri 内运行时启用，便于 UI 调试） */
const mockState = {
  running: false,
  mode: "stopped" as Snapshot["mode"],
  traffic: { up: 0, down: 0, totalUp: 0, totalDown: 0, connections: 0 } as Traffic,
  sources: mockSources,
  settings: {
    mixedPort: 7890,
    controllerPort: 9090,
    secret: "demo",
    allowLan: false,
    browserUrl: "https://www.google.com",
    tunStack: "gvisor",
    tunMtu: 1500,
    currentProfile: "cloud-ip1",
    mode: "rule",
    closeToTray: false,
    autoFailover: true,
    probeUrl: "http://www.gstatic.com/generate_204",
    probeInterval: 60,
    failThreshold: 3,
  } as Settings,
};

const mockProfiles = [
  {
    name: "default",
    fileName: "default.yaml",
    size: 1993,
    updated: Math.floor(Date.now() / 1000) - 3600,
    source: null,
    proxies: 1,
  },
  {
    name: "sub-1732000000",
    fileName: "sub-1732000000.yaml",
    size: 48210,
    updated: Math.floor(Date.now() / 1000) - 86400,
    source: "https://example.com/api/v1/client/subscribe?token=xxx",
    proxies: 42,
  },
];

function mockSnapshot(): Snapshot {
  const current = Number((mockState.settings.currentProfile.match(/cloud-ip(\d+)/) || [])[1]) || null;
  return {
    running: mockState.running,
    mode: mockState.mode,
    elevated: true,
    coreFound: true,
    coreVersion: "v1.19.30",
    sysproxyEnabled: mockState.running && mockState.mode === "proxy",
    sysproxyServer: "127.0.0.1:7890",
    profile: mockState.settings.currentProfile,
    profiles: mockProfiles,
    uptime: mockState.running ? 128 : 0,
    settings: mockState.settings,
    paths: {
      root: "C:\\Users\\KaiHsens\\Desktop\\Klash",
      core: "C:\\Users\\KaiHsens\\Desktop\\Klash\\runtime\\core",
      profiles: "C:\\Users\\KaiHsens\\Desktop\\Klash\\profiles",
      work: "C:\\Users\\KaiHsens\\Desktop\\Klash\\runtime\\work",
    },
    logTail: [
      "time=\"2026-12-21T12:00:00Z\" level=info msg=\"Start initial configuration in progress\"",
      "time=\"2026-12-21T12:00:00Z\" level=info msg=\"Initial configuration is loaded\"",
      "time=\"2026-12-21T12:00:00Z\" level=info msg=\"RESTful API listening at: 127.0.0.1:9090\"",
      "time=\"2026-12-21T12:00:01Z\" level=info msg=\"Mixed proxy listening at: [::]:7890\"",
      "time=\"2026-12-21T12:00:01Z\" level=info msg=\"TUN adapter created: Klash\"",
    ],
    appVersion: "0.1.0",
    currentPool: current,
    pools: mockState.sources.pools.map((p) => ({
      index: p.index,
      label: p.label,
      enabled: p.enabled,
      active: p.index === current,
      tested: p.enabled,
      healthy: p.index === current,
      delay: p.index === current ? 186 : 0,
      checkedAt: Math.floor(Date.now() / 1000),
      message: "",
    })),
    sources: mockState.sources,
  };
}

const mockProxies: ProxiesResponse = {
  proxies: {
    GLOBAL: { type: "Selector", now: "🚀 节点选择", all: ["🚀 节点选择", "DIRECT"] },
    "🚀 节点选择": {
      type: "Selector",
      now: "🇯🇵 日本 01",
      all: ["♻️ 自动选择", "DIRECT", "🇯🇵 日本 01", "🇭🇰 香港 02", "🇸🇬 新加坡 03"],
    },
    "♻️ 自动选择": {
      type: "URLTest",
      now: "🇭🇰 香港 02",
      all: ["🇯🇵 日本 01", "🇭🇰 香港 02", "🇸🇬 新加坡 03"],
    },
  },
};

function delayHistory(...values: number[]) {
  return values.map((delay, i) => ({ time: new Date(Date.now() - i * 60000).toISOString(), delay }));
}

async function mockCall<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  switch (cmd) {
    case "get_snapshot":
      return mockSnapshot() as T;
    case "get_traffic": {
      const t = mockState.traffic;
      if (mockState.running) {
        t.up = 12000 + Math.floor(Math.random() * 40000);
        t.down = 180000 + Math.floor(Math.random() * 900000);
        t.connections = 12 + Math.floor(Math.random() * 30);
      } else {
        t.up = 0;
        t.down = 0;
        t.connections = 0;
      }
      return { ...t } as T;
    }
    case "get_proxies":
      if (!mockState.running) throw new Error("内核未运行");
      return mockProxies as T;
    case "start_engine":
      mockState.running = true;
      mockState.mode = (args?.mode as Snapshot["mode"]) ?? "proxy";
      await new Promise((r) => setTimeout(r, 400));
      return mockSnapshot() as T;
    case "stop_engine":
      mockState.running = false;
      mockState.mode = "stopped";
      return mockSnapshot() as T;
    case "save_settings":
      mockState.settings = args?.settings as Settings;
      return mockSnapshot() as T;
    case "set_clash_mode": {
      mockState.settings.mode = args?.mode as Settings["mode"];
      return mockSnapshot() as T;
    }
    case "use_profile":
      mockState.settings.currentProfile = args?.name as string;
      return mockSnapshot() as T;
    case "test_delay":
      await new Promise((r) => setTimeout(r, 300));
      return (80 + Math.floor(Math.random() * 220)) as T;
    case "probe_pool":
      await new Promise((r) => setTimeout(r, 300));
      return mockSnapshot() as T;
    case "auto_failover_now":
      await new Promise((r) => setTimeout(r, 600));
      mockState.settings.currentProfile = "cloud-ip2";
      return mockSnapshot() as T;
    case "test_all_pools":
      await new Promise((r) => setTimeout(r, 800));
      return "已测完 6 个池，5 个可通，最快：IP1 186ms" as T;
    case "list_sources":
      return mockState.sources as T;
    case "save_sources":
      mockState.sources = args?.sources as Sources;
      return mockSnapshot() as T;
    case "cloud_update":
      mockState.settings.currentProfile = `cloud-ip${args?.index as number}`;
      return mockSnapshot() as T;
    default:
      return true as T;
  }
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!inTauri) return mockCall<T>(cmd, args);
  return invoke<T>(cmd, args);
}

export const api = {
  snapshot: () => call<Snapshot>("get_snapshot"),
  traffic: () => call<Traffic>("get_traffic"),
  start: (mode: "proxy" | "tun") => call<Snapshot>("start_engine", { mode }),
  stop: () => call<Snapshot>("stop_engine"),
  setClashMode: (mode: string) => call<Snapshot>("set_clash_mode", { mode }),
  proxies: () => call<ProxiesResponse>("get_proxies"),
  delay: (name: string) => call<number>("test_delay", { name }),
  select: (group: string, name: string) => call<void>("select_proxy", { group, name }),
  importUrl: (url: string, name?: string) =>
    call<Snapshot["profiles"]>("import_profile_url", { url, name: name || null }),
  updateProfile: (name: string) => call<Snapshot["profiles"]>("update_profile", { name }),
  deleteProfile: (name: string) => call<Snapshot>("delete_profile", { name }),
  useProfile: (name: string) => call<Snapshot>("use_profile", { name }),
  cloudUpdate: (index: number) => call<Snapshot>("cloud_update", { index }),
  probePool: () => call<Snapshot>("probe_pool"),
  autoFailover: () => call<Snapshot>("auto_failover_now"),
  testAllPools: () => call<string>("test_all_pools"),
  sources: () => call<Sources>("list_sources"),
  saveSources: (sources: Sources) => call<Snapshot>("save_sources", { sources }),
  saveSettings: (settings: Settings) => call<Snapshot>("save_settings", { settings }),
  clearLog: () => call<void>("clear_log"),
  relaunchElevated: (mode?: string) => call<void>("relaunch_elevated", { mode: mode ?? null }),
  openBrowser: () => call<void>("open_browser_cmd"),
  openUrl: (url: string) => call<void>("open_url", { url }),
};

export { delayHistory };
export type { ProxiesResponse };
