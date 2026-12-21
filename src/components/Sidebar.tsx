import type { RunMode } from "../lib/types";

const items: { key: string; label: string; icon: JSX.Element }[] = [
  {
    key: "dashboard",
    label: "仪表盘",
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8">
        <rect x="3" y="3" width="7" height="7" rx="2" />
        <rect x="14" y="3" width="7" height="7" rx="2" />
        <rect x="3" y="14" width="7" height="7" rx="2" />
        <rect x="14" y="14" width="7" height="7" rx="2" />
      </svg>
    ),
  },
  {
    key: "proxy",
    label: "代理",
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8">
        <circle cx="12" cy="12" r="9" />
        <path d="M3 12h18M12 3c2.6 3 2.6 15 0 18M12 3c-2.6 3-2.6 15 0 18" />
      </svg>
    ),
  },
  {
    key: "profiles",
    label: "配置",
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8">
        <path d="M4 6h16M4 12h16M4 18h10" />
      </svg>
    ),
  },
  {
    key: "logs",
    label: "日志",
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8">
        <rect x="3" y="4" width="18" height="16" rx="3" />
        <path d="M7 9l3 3-3 3M13 15h4" />
      </svg>
    ),
  },
  {
    key: "settings",
    label: "设置",
    icon: (
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8">
        <circle cx="12" cy="12" r="3.2" />
        <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-2.9 1.2 2 2 0 1 1-4 0 1.7 1.7 0 0 0-2.9-1.2l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1A1.7 1.7 0 0 0 3 15a2 2 0 1 1 0-4 1.7 1.7 0 0 0 1.4-2.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1A1.7 1.7 0 0 0 10 4a2 2 0 1 1 4 0 1.7 1.7 0 0 0 2.9 1.4l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1A1.7 1.7 0 0 0 21 11a2 2 0 1 1 0 4z" />
      </svg>
    ),
  },
];

export default function Sidebar({
  page,
  onNavigate,
  mode,
  version,
}: {
  page: string;
  onNavigate: (p: string) => void;
  mode: RunMode;
  version: string;
}) {
  const modeText = mode === "stopped" ? "已停止" : mode === "proxy" ? "系统代理" : "TUN 模式";
  const tone = mode === "stopped" ? "off" : mode === "proxy" ? "proxy" : "tun";
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark">K</div>
        <div className="brand-text">
          <strong>Klash</strong>
          <span>v{version}</span>
        </div>
      </div>

      <nav className="nav">
        {items.map((it) => (
          <button
            key={it.key}
            className={`nav-item${page === it.key ? " active" : ""}`}
            onClick={() => onNavigate(it.key)}
          >
            {it.icon}
            <span>{it.label}</span>
          </button>
        ))}
      </nav>

      <div className={`mode-chip ${tone}`}>
        <i />
        {modeText}
      </div>
    </aside>
  );
}
