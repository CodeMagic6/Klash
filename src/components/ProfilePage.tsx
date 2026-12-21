import { useState } from "react";
import type { Snapshot } from "../lib/types";
import { Badge, Empty, formatBytes, formatTime } from "./ui";

export default function ProfilePage({
  snapshot,
  busy,
  onUse,
  onUpdate,
  onDelete,
  onCloudUpdate,
  onImport,
}: {
  snapshot: Snapshot;
  busy: boolean;
  onUse: (name: string) => void;
  onUpdate: (name: string) => void;
  onDelete: (name: string) => void;
  onCloudUpdate: (index: number) => void;
  onImport: (url: string, name: string) => void;
}) {
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");

  return (
    <div className="profile-page">
      <div className="card import-card">
        <div className="card-head">
          <h3>导入订阅</h3>
          <span className="hint">支持 Clash / Mihomo 订阅链接</span>
        </div>
        <div className="import-row">
          <input
            className="input"
            placeholder="https://example.com/api/v1/client/subscribe?token=..."
            value={url}
            onChange={(e) => setUrl(e.target.value)}
          />
          <input
            className="input narrow"
            placeholder="备注名（可选）"
            value={name}
            onChange={(e) => setName(e.target.value)}
          />
          <button
            className="btn primary"
            disabled={busy || !url.trim()}
            onClick={() => {
              onImport(url.trim(), name.trim());
              setUrl("");
              setName("");
            }}
          >
            导入
          </button>
        </div>
      </div>

      <div className="card">
        <div className="card-head">
          <h3>本地配置</h3>
          <span className="hint">配置文件目录：{snapshot.paths.profiles}</span>
        </div>
        {snapshot.profiles.length === 0 ? (
          <Empty text="暂无配置" />
        ) : (
          <div className="profile-list">
            {snapshot.profiles.map((p) => {
              const current = p.name === snapshot.profile;
              return (
                <div key={p.name} className={`profile-item${current ? " current" : ""}`}>
                  <div className="profile-icon">{p.name.slice(0, 1).toUpperCase()}</div>
                  <div className="profile-main">
                    <div className="profile-title">
                      <strong>{p.name}</strong>
                      {current && <Badge tone="accent">使用中</Badge>}
                      {p.source && <Badge tone="muted">订阅</Badge>}
                    </div>
                    <span className="profile-sub">
                      {p.proxies} 个节点 · {formatBytes(p.size)} · {formatTime(p.updated)} 更新
                    </span>
                    {p.source && <span className="profile-url">{p.source}</span>}
                  </div>
                  <div className="profile-actions">
                    {!current && (
                      <button className="btn small" disabled={busy} onClick={() => onUse(p.name)}>
                        使用
                      </button>
                    )}
                    {p.source && (
                      <button className="btn small ghost" disabled={busy} onClick={() => onUpdate(p.name)}>
                        更新
                      </button>
                    )}
                    <button
                      className="btn small danger"
                      disabled={busy || current || p.name === "default"}
                      onClick={() => onDelete(p.name)}
                    >
                      删除
                    </button>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <div className="card">
        <div className="card-head">
          <h3>云端节点更新</h3>
          <span className="hint">沿用 ChromeGo 的 ip1~ip6 更新源，遇到封锁时逐个尝试</span>
        </div>
        <div className="ip-grid">
          {[1, 2, 3, 4, 5, 6].map((i) => (
            <button
              key={i}
              className={`ip-tile${snapshot.profile === `cloud-ip${i}` ? " active" : ""}`}
              disabled={busy}
              onClick={() => onCloudUpdate(i)}
            >
              <strong>IP{i}</strong>
              <span>更新并选用</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
