export type RunMode = "stopped" | "proxy" | "tun";
export type ClashMode = "rule" | "global" | "direct";

export interface Settings {
  mixedPort: number;
  controllerPort: number;
  secret: string;
  allowLan: boolean;
  launchBrowser: boolean;
  browserUrl: string;
  tunStack: string;
  tunMtu: number;
  currentProfile: string;
  mode: ClashMode;
  closeToTray: boolean;
}

export interface ProfileItem {
  name: string;
  fileName: string;
  size: number;
  updated: number;
  source?: string | null;
  proxies: number;
}

export interface Paths {
  root: string;
  core: string;
  profiles: string;
  work: string;
}

export interface Snapshot {
  running: boolean;
  mode: RunMode;
  elevated: boolean;
  coreFound: boolean;
  coreVersion: string;
  sysproxyEnabled: boolean;
  sysproxyServer: string;
  profile: string;
  profiles: ProfileItem[];
  uptime: number;
  settings: Settings;
  paths: Paths;
  logTail: string[];
  appVersion: string;
}

export interface Traffic {
  up: number;
  down: number;
  totalUp: number;
  totalDown: number;
  connections: number;
}

export interface ProxyNode {
  type: string;
  now?: string;
  all?: string[];
  history?: { time: string; delay: number }[];
  alive?: boolean;
  udp?: boolean;
}

export interface ProxiesResponse {
  proxies: Record<string, ProxyNode>;
}
