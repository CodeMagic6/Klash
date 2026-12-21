import { useEffect, useRef, useState } from "react";
import type { Settings, Snapshot } from "../lib/types";
import { Badge, Switch } from "./ui";

export default function SettingsPage({
  snapshot,
  busy,
  onSave,
  onRelaunch,
  onOpenUrl,
}: {
  snapshot: Snapshot;
  busy: boolean;
  onSave: (s: Settings) => void;
  onRelaunch: () => void;
  onOpenUrl: (url: string) => void;
}) {
  const [form, setForm] = useState<Settings>(snapshot.settings);
  // 用户改动后不再被 2 秒一次的轮询快照覆盖
  const dirty = useRef(false);

  useEffect(() => {
    if (!dirty.current) setForm(snapshot.settings);
  }, [snapshot.settings]);

  function patch(p: Partial<Settings>) {
    dirty.current = true;
    setForm((f) => ({ ...f, ...p }));
  }

  return (
    <div className="settings-page">
      <div className="card">
        <div className="card-head">
          <h3>网络</h3>
          <span className="hint">改动在下次连接时生效</span>
        </div>
        <div className="form-grid">
          <label>
            <span>混合端口</span>
            <input
              className="input"
              type="number"
              value={form.mixedPort}
              onChange={(e) => patch({ mixedPort: Number(e.target.value) })}
            />
          </label>
          <label>
            <span>控制器端口</span>
            <input
              className="input"
              type="number"
              value={form.controllerPort}
              onChange={(e) => patch({ controllerPort: Number(e.target.value) })}
            />
          </label>
          <label className="row">
            <span>允许局域网连接</span>
            <Switch checked={form.allowLan} onChange={(v) => patch({ allowLan: v })} />
          </label>
        </div>
      </div>

      <div className="card">
        <div className="card-head">
          <h3>TUN 模块</h3>
          <Badge tone={snapshot.elevated ? "ok" : "warn"}>
            {snapshot.elevated ? "管理员权限正常" : "需要管理员权限"}
          </Badge>
        </div>
        <div className="form-grid">
          <label>
            <span>协议栈</span>
            <select
              className="input"
              value={form.tunStack}
              onChange={(e) => patch({ tunStack: e.target.value })}
            >
              <option value="gvisor">gvisor（推荐，兼容性最好）</option>
              <option value="system">system（性能更好）</option>
              <option value="mixed">mixed</option>
            </select>
          </label>
          <label>
            <span>MTU</span>
            <input
              className="input"
              type="number"
              value={form.tunMtu}
              onChange={(e) => patch({ tunMtu: Number(e.target.value) })}
            />
          </label>
        </div>
        <p className="note">
          TUN 依赖 <code>runtime/core/wintun.dll</code>，会自动创建虚拟网卡并接管全部流量；
          首次开启需要在 UAC 提示中允许管理员权限。
        </p>
        {!snapshot.elevated && (
          <button className="btn" disabled={busy} onClick={onRelaunch}>
            以管理员身份重启 Klash
          </button>
        )}
      </div>

      <div className="card">
        <div className="card-head">
          <h3>IP 池健康检测</h3>
          <span className="hint">探针只作判据，失效时才自动换池</span>
        </div>
        <div className="form-grid">
          <label className="row">
            <span>失效后自动换池</span>
            <Switch
              checked={form.autoFailover}
              onChange={(v) => patch({ autoFailover: v })}
            />
          </label>
          <label>
            <span>连续失败阈值</span>
            <input
              className="input"
              type="number"
              min={1}
              max={10}
              value={form.failThreshold}
              onChange={(e) => patch({ failThreshold: Number(e.target.value) })}
            />
          </label>
          <label>
            <span>巡检间隔（秒）</span>
            <input
              className="input"
              type="number"
              min={15}
              max={3600}
              value={form.probeInterval}
              onChange={(e) => patch({ probeInterval: Number(e.target.value) })}
            />
          </label>
          <label>
            <span>探针地址</span>
            <input
              className="input wide"
              value={form.probeUrl}
              onChange={(e) => patch({ probeUrl: e.target.value })}
            />
          </label>
        </div>
        <p className="note">
          探针经内核代理端口请求（默认 <code>generate_204</code>），返回 204/200 视为当前池健康；
          连续失败达到阈值后自动跳过当前池，按「配置 → IP 源与镜像」的顺序下载、校验并热重启。
          建议探针间隔不要小于 30 秒，避免频繁打流量。
        </p>
      </div>

      <div className="card">
        <div className="card-head">
          <h3>浏览器</h3>
          <span className="hint">保留原版 ChromeGo 的一键开浏览器行为</span>
        </div>
        <div className="form-grid">
          <label className="row">
            <span>连接后自动打开浏览器</span>
            <Switch checked={form.launchBrowser} onChange={(v) => patch({ launchBrowser: v })} />
          </label>
          <label>
            <span>浏览器首页</span>
            <input
              className="input wide"
              value={form.browserUrl}
              onChange={(e) => patch({ browserUrl: e.target.value })}
            />
          </label>
        </div>
      </div>

      <div className="card">
        <div className="card-head">
          <h3>路径</h3>
        </div>
        <div className="path-list">
          <div>
            <span>根目录</span>
            <code>{snapshot.paths.root}</code>
          </div>
          <div>
            <span>内核</span>
            <code>{snapshot.paths.core}</code>
          </div>
          <div>
            <span>配置</span>
            <code>{snapshot.paths.profiles}</code>
          </div>
          <div>
            <span>运行时</span>
            <code>{snapshot.paths.work}</code>
          </div>
        </div>
      </div>

      <div className="settings-footer">
        <button
          className="btn primary"
          disabled={busy}
          onClick={() => {
            dirty.current = false;
            onSave(form);
          }}
        >
          保存设置
        </button>
        <button
          className="btn ghost"
          onClick={() => onOpenUrl("https://github.com/CodeMagic6/Klash")}
        >
          项目主页
        </button>
      </div>
    </div>
  );
}
