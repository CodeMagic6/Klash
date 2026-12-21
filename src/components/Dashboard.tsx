import type { Snapshot, Traffic } from "../lib/types";
import {
  Badge,
  Empty,
  Sparkline,
  formatDuration,
  formatSpeed,
  formatTime,
} from "./ui";

export default function Dashboard({
  snapshot,
  traffic,
  upHistory,
  downHistory,
  busy,
  onStart,
  onStop,
  onOpenBrowser,
  onNavigate,
}: {
  snapshot: Snapshot;
  traffic: Traffic;
  upHistory: number[];
  downHistory: number[];
  busy: boolean;
  onStart: (mode: "proxy" | "tun") => void;
  onStop: () => void;
  onOpenBrowser: () => void;
  onNavigate: (p: string) => void;
}) {
  const running = snapshot.running;
  const profile = snapshot.profiles.find((p) => p.name === snapshot.profile);
  const modeLabel = snapshot.mode === "tun" ? "TUN 模式" : snapshot.mode === "proxy" ? "系统代理" : "未运行";

  return (
    <div className="dashboard">
      <section className="hero card">
        <div className={`power-ring ${running ? "on" : ""} ${snapshot.mode}`}>
          <svg viewBox="0 0 120 120">
            <circle className="ring-bg" cx="60" cy="60" r="52" />
            <circle className="ring-fg" cx="60" cy="60" r="52" />
          </svg>
          <div className="power-inner">
            <span className="power-state">{running ? "已连接" : "已断开"}</span>
            <span className="power-mode">{modeLabel}</span>
          </div>
        </div>

        <div className="hero-actions">
          <div className="mode-switch">
            <button
              className={`mode-btn${running && snapshot.mode === "proxy" ? " active" : ""}`}
              disabled={busy}
              onClick={() => onStart("proxy")}
            >
              <strong>系统代理</strong>
              <span>保留原版 VPN 服务 · 端口 {snapshot.settings.mixedPort}</span>
            </button>
            <button
              className={`mode-btn${running && snapshot.mode === "tun" ? " active" : ""}`}
              disabled={busy}
              onClick={() => onStart("tun")}
            >
              <strong>TUN 模式</strong>
              <span>虚拟网卡全局接管 · wintun 驱动</span>
            </button>
          </div>

          <div className="hero-buttons">
            <button className="btn primary" disabled={busy} onClick={running ? onStop : () => onStart("proxy")}>
              {busy ? "处理中..." : running ? "断开连接" : "一键连接"}
            </button>
            <button className="btn" onClick={onOpenBrowser} disabled={!running}>
              打开浏览器
            </button>
            <button className="btn ghost" onClick={() => onNavigate("proxy")}>
              节点管理
            </button>
          </div>
        </div>
      </section>

      <section className="stats">
        <div className="stat card">
          <div className="stat-head">
            <span>下行速率</span>
            <b className="down">{formatSpeed(traffic.down)}</b>
          </div>
          <Sparkline values={downHistory} color="#1FD1A9" width={220} height={48} />
        </div>
        <div className="stat card">
          <div className="stat-head">
            <span>上行速率</span>
            <b className="up">{formatSpeed(traffic.up)}</b>
          </div>
          <Sparkline values={upHistory} color="#4C9AFF" width={220} height={48} />
        </div>
        <div className="stat card small">
          <span>活动连接</span>
          <b>{traffic.connections}</b>
          <em>条</em>
        </div>
        <div className="stat card small">
          <span>运行时长</span>
          <b>{formatDuration(snapshot.uptime)}</b>
        </div>
      </section>

      <section className="grid-2">
        <div className="card info-card">
          <div className="card-head">
            <h3>当前配置</h3>
            <button className="link" onClick={() => onNavigate("profiles")}>
              管理
            </button>
          </div>
          <div className="profile-row">
            <div className="profile-icon">{snapshot.profile.slice(0, 1).toUpperCase()}</div>
            <div className="profile-meta">
              <strong>{snapshot.profile}</strong>
              <span>
                {profile ? `${profile.proxies} 个节点 · ${formatTime(profile.updated)} 更新` : "配置文件读取中"}
              </span>
            </div>
            <Badge tone={snapshot.settings.mode === "rule" ? "accent" : "muted"}>
              {snapshot.settings.mode === "rule" ? "规则" : snapshot.settings.mode === "global" ? "全局" : "直连"}
            </Badge>
          </div>
          <div className="kv">
            <div>
              <span>内核</span>
              <b>{snapshot.coreVersion || "未启动"}</b>
            </div>
            <div>
              <span>系统代理</span>
              <b>{snapshot.sysproxyEnabled ? snapshot.sysproxyServer || "已开启" : "关闭"}</b>
            </div>
            <div>
              <span>管理员</span>
              <b>{snapshot.elevated ? "已提权" : "普通权限"}</b>
            </div>
            <div>
              <span>累计流量</span>
              <b>
                ↑{formatSpeed(traffic.totalUp)} / ↓{formatSpeed(traffic.totalDown)}
              </b>
            </div>
          </div>
        </div>

        <div className="card info-card">
          <div className="card-head">
            <h3>内核日志</h3>
            <button className="link" onClick={() => onNavigate("logs")}>
              查看全部
            </button>
          </div>
          {snapshot.logTail.length === 0 ? (
            <Empty text="暂无日志，启动内核后这里会显示实时输出" />
          ) : (
            <pre className="log-preview">{snapshot.logTail.slice(-7).join("\n")}</pre>
          )}
        </div>
      </section>
    </div>
  );
}
