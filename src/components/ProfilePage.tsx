import { useEffect, useRef, useState } from "react";
import type { Snapshot, Sources } from "../lib/types";
import { Badge, Empty, Switch, formatBytes, formatTime } from "./ui";

const DEFAULT_PATH = "/backup/img/1/2/ipp/clash.meta2/{index}/config.yaml";

export default function ProfilePage({
  snapshot,
  busy,
  onUse,
  onUpdate,
  onDelete,
  onCloudUpdate,
  onImport,
  onProbe,
  onFailoverNow,
  onToggleFailover,
  onSaveSources,
  onTestAll,
}: {
  snapshot: Snapshot;
  busy: boolean;
  onUse: (name: string) => void;
  onUpdate: (name: string) => void;
  onDelete: (name: string) => void;
  onCloudUpdate: (index: number) => void;
  onImport: (url: string, name: string) => void;
  onProbe: () => void;
  onFailoverNow: () => void;
  onToggleFailover: (v: boolean) => void;
  onSaveSources: (sources: Sources) => void;
  onTestAll: () => void;
}) {
  const [url, setUrl] = useState("");
  const [name, setName] = useState("");
  const [draft, setDraft] = useState<Sources>(snapshot.sources);
  const dirty = useRef(false);

  useEffect(() => {
    if (!dirty.current) setDraft(snapshot.sources);
  }, [snapshot.sources]);

  function patchSources(fn: (s: Sources) => Sources) {
    dirty.current = true;
    setDraft((s) => fn(s));
  }

  const canControl = snapshot.running && !busy;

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
          <div className="head-tools">
            <label className="inline-switch">
              自动换池
              <Switch checked={snapshot.settings.autoFailover} onChange={onToggleFailover} />
            </label>
            <button className="btn small ghost" disabled={!canControl} onClick={onProbe}>
              立即检测
            </button>
            <button className="btn small ghost" disabled={!canControl} onClick={onFailoverNow}>
              立即换池
            </button>
            <button className="btn small" disabled={busy} onClick={onTestAll}>
              全部测速
            </button>
          </div>
        </div>
        <div className="ip-grid">
          {snapshot.pools.map((p) => {
            const tone = !p.enabled
              ? "off"
              : !p.tested
              ? "idle"
              : p.healthy
              ? "healthy"
              : "failed";
            return (
              <button
                key={p.index}
                className={`ip-tile ${tone}${p.active ? " active" : ""}`}
                disabled={busy || !p.enabled}
                onClick={() => onCloudUpdate(p.index)}
                title={p.message || (p.tested ? `最近检测：${formatTime(p.checkedAt)}` : "尚未检测")}
              >
                <strong>{p.label}</strong>
                <span className="ip-state">
                  {!p.enabled
                    ? "已停用"
                    : !p.tested
                    ? "未测"
                    : p.healthy
                    ? `${p.delay} ms`
                    : "失效"}
                </span>
                {p.active && <span className="ip-tag">使用中</span>}
              </button>
            );
          })}
        </div>
        <p className="note">
          点击池 = 下载该池配置并选用；「立即检测」会经内核代理端口请求探针地址，
          探针通了才算健康。测速只作判据，换池才是真正动作：连续失败达到阈值后，
          自动按列表顺序跳过当前池、下载校验并热重启，全部失败会回滚到原配置。
          「全部测速」会为每个池单独起一个内核实例并发测延迟（不再一个等一个），
          也不影响你正在用的连接；测完若开着自动换池，会直接切到延迟最低的可用池。
        </p>
      </div>

      <div className="card">
        <div className="card-head">
          <h3>IP 源与镜像</h3>
          <span className="hint">默认沿用 ChromeGo 的 6 个池 + 2 个镜像，可直接增删启停</span>
        </div>

        <div className="source-section">
          <div className="source-head">
            <h4>镜像前缀</h4>
            <button
              className="btn small ghost"
              disabled={busy}
              onClick={() =>
                patchSources((s) => ({
                  ...s,
                  mirrors: [...s.mirrors, { url: "", enabled: true }],
                }))
              }
            >
              添加镜像
            </button>
          </div>
          {draft.mirrors.map((m, i) => (
            <div className="source-row" key={`mirror-${i}`}>
              <input
                className="input"
                placeholder="https://镜像域名/路径前缀"
                value={m.url}
                onChange={(e) =>
                  patchSources((s) => ({
                    ...s,
                    mirrors: s.mirrors.map((x, j) => (j === i ? { ...x, url: e.target.value } : x)),
                  }))
                }
              />
              <Switch
                checked={m.enabled}
                onChange={(v) =>
                  patchSources((s) => ({
                    ...s,
                    mirrors: s.mirrors.map((x, j) => (j === i ? { ...x, enabled: v } : x)),
                  }))
                }
              />
              <button
                className="btn small danger"
                disabled={busy}
                onClick={() =>
                  patchSources((s) => ({ ...s, mirrors: s.mirrors.filter((_, j) => j !== i) }))
                }
              >
                删除
              </button>
            </div>
          ))}
          {draft.mirrors.length === 0 && <Empty text="没有镜像，下载会直接失败" />}
        </div>

        <div className="source-section">
          <div className="source-head">
            <h4>IP 池</h4>
            <button
              className="btn small ghost"
              disabled={busy}
              onClick={() =>
                patchSources((s) => {
                  const next = Math.min(
                    99,
                    s.pools.reduce((max, p) => Math.max(max, p.index), 0) + 1
                  );
                  return {
                    ...s,
                    pools: [
                      ...s.pools,
                      { index: next, label: `IP${next}`, path: DEFAULT_PATH, enabled: true },
                    ],
                  };
                })
              }
            >
              添加池
            </button>
          </div>
          {draft.pools.map((p, i) => (
            <div className="source-row" key={`pool-${p.index}`}>
              <input
                className="input tiny"
                value={p.label}
                onChange={(e) =>
                  patchSources((s) => ({
                    ...s,
                    pools: s.pools.map((x, j) => (i === j ? { ...x, label: e.target.value } : x)),
                  }))
                }
              />
              <input
                className="input"
                placeholder="{index} 会被替换成池编号"
                value={p.path}
                onChange={(e) =>
                  patchSources((s) => ({
                    ...s,
                    pools: s.pools.map((x, j) => (i === j ? { ...x, path: e.target.value } : x)),
                  }))
                }
              />
              <Switch
                checked={p.enabled}
                onChange={(v) =>
                  patchSources((s) => ({
                    ...s,
                    pools: s.pools.map((x, j) => (i === j ? { ...x, enabled: v } : x)),
                  }))
                }
              />
              <button
                className="btn small danger"
                disabled={busy}
                onClick={() =>
                  patchSources((s) => ({ ...s, pools: s.pools.filter((_, j) => j !== i) }))
                }
              >
                删除
              </button>
            </div>
          ))}
        </div>

        <div className="source-foot">
          <button
            className="btn primary"
            disabled={busy}
            onClick={() => {
              dirty.current = false;
              onSaveSources(draft);
            }}
          >
            保存源配置
          </button>
          <span className="hint">保存后立即生效，自动换池会按这里的顺序尝试</span>
        </div>
      </div>
    </div>
  );
}
