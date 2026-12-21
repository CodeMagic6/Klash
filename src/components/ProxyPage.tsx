import { useMemo, useState } from "react";
import type { ProxiesResponse, Snapshot } from "../lib/types";
import { Badge, Empty, delayTone } from "./ui";

const GROUP_TYPES = ["Selector", "URLTest", "Fallback", "LoadBalance", "Relay"];

export default function ProxyPage({
  snapshot,
  proxies,
  loading,
  onSelect,
  onDelay,
  onSetMode,
  onRefresh,
}: {
  snapshot: Snapshot;
  proxies: ProxiesResponse | null;
  loading: boolean;
  onSelect: (group: string, name: string) => void;
  onDelay: (name: string) => Promise<number>;
  onSetMode: (mode: string) => void;
  onRefresh: () => void;
}) {
  const [delays, setDelays] = useState<Record<string, number>>({});
  const [testing, setTesting] = useState<Record<string, boolean>>({});

  const groups = useMemo(() => {
    if (!proxies) return [];
    return Object.entries(proxies.proxies)
      .filter(([name, node]) => name !== "GLOBAL" && GROUP_TYPES.includes(node.type))
      .map(([name, node]) => ({ name, node }));
  }, [proxies]);

  async function testOne(name: string) {
    setTesting((s) => ({ ...s, [name]: true }));
    try {
      const d = await onDelay(name);
      setDelays((s) => ({ ...s, [name]: d }));
    } catch {
      setDelays((s) => ({ ...s, [name]: -1 }));
    } finally {
      setTesting((s) => ({ ...s, [name]: false }));
    }
  }

  async function testGroup(nodes: string[]) {
    const targets = nodes.filter((n) => n !== "DIRECT" && n !== "REJECT");
    setTesting((s) => {
      const next = { ...s };
      targets.forEach((n) => (next[n] = true));
      return next;
    });
    await Promise.all(
      targets.map(async (n) => {
        try {
          const d = await onDelay(n);
          setDelays((s) => ({ ...s, [n]: d }));
        } catch {
          setDelays((s) => ({ ...s, [n]: -1 }));
        } finally {
          setTesting((s) => ({ ...s, [n]: false }));
        }
      })
    );
  }

  function delayOf(name: string, node?: { history?: { delay: number }[] }) {
    if (delays[name] !== undefined) return delays[name];
    const last = node?.history?.[node.history.length - 1];
    return last ? last.delay : undefined;
  }

  return (
    <div className="proxy-page">
      <div className="toolbar">
        <div className="segmented">
          {[
            { key: "rule", label: "规则" },
            { key: "global", label: "全局" },
            { key: "direct", label: "直连" },
          ].map((m) => (
            <button
              key={m.key}
              className={snapshot.settings.mode === m.key ? "active" : ""}
              onClick={() => onSetMode(m.key)}
            >
              {m.label}
            </button>
          ))}
        </div>
        <div className="toolbar-right">
          <Badge tone={snapshot.running ? "ok" : "muted"}>
            {snapshot.running ? `内核 ${snapshot.coreVersion}` : "内核未运行"}
          </Badge>
          <button className="btn small" onClick={onRefresh} disabled={!snapshot.running || loading}>
            刷新
          </button>
        </div>
      </div>

      {!snapshot.running ? (
        <div className="card">
          <Empty text="请先在仪表盘启动内核，才能查看和切换节点" />
        </div>
      ) : loading && !proxies ? (
        <div className="card">
          <Empty text="正在读取节点..." />
        </div>
      ) : groups.length === 0 ? (
        <div className="card">
          <Empty text="当前配置没有代理组，请到「配置」页更换包含 proxy-groups 的配置" />
        </div>
      ) : (
        <div className="group-list">
          {groups.map(({ name, node }) => {
            const nodes = node.all ?? [];
            const current = node.now ?? "";
            return (
              <section key={name} className="card group-card">
                <div className="group-head">
                  <div className="group-title">
                    <h3>{name}</h3>
                    <Badge tone="muted">{node.type}</Badge>
                  </div>
                  <div className="group-head-right">
                    <span className="group-current">{current}</span>
                    <button className="btn small ghost" onClick={() => testGroup(nodes)}>
                      测速全部
                    </button>
                  </div>
                </div>
                <div className="node-grid">
                  {nodes.map((n) => {
                    const d = delayOf(n, proxies?.proxies[n]);
                    const isCurrent = n === current;
                    return (
                      <button
                        key={`${name}-${n}`}
                        className={`node${isCurrent ? " selected" : ""}`}
                        onClick={() => onSelect(name, n)}
                      >
                        <span className="node-name">{n}</span>
                        <span
                          className={`delay delay-${delayTone(d)}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            void testOne(n);
                          }}
                          title="点击测速"
                        >
                          {testing[n] ? "..." : d === undefined ? "测速" : d < 0 ? "超时" : `${d}ms`}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </section>
            );
          })}
        </div>
      )}
    </div>
  );
}
