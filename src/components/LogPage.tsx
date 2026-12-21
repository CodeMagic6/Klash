import { useEffect, useRef, useState } from "react";

export default function LogPage({
  logTail,
  onClear,
}: {
  logTail: string[];
  onClear: () => void;
}) {
  const [filter, setFilter] = useState("");
  const bottomRef = useRef<HTMLDivElement>(null);

  const lines = filter
    ? logTail.filter((l) => l.toLowerCase().includes(filter.toLowerCase()))
    : logTail;

  useEffect(() => {
    bottomRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [lines.length]);

  return (
    <div className="log-page">
      <div className="toolbar">
        <input
          className="input"
          placeholder="过滤关键字，如 error / tun / dns"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
        <button className="btn small ghost" onClick={onClear}>
          清空
        </button>
      </div>
      <div className="card log-box">
        {lines.length === 0 ? (
          <div className="empty">暂无日志</div>
        ) : (
          <pre>
            {lines.map((l, i) => (
              <div
                key={i}
                className={
                  l.includes("error") || l.includes("ERRO")
                    ? "log-line err"
                    : l.includes("warn") || l.includes("WARN")
                    ? "log-line warn"
                    : "log-line"
                }
              >
                {l}
              </div>
            ))}
            <div ref={bottomRef} />
          </pre>
        )}
      </div>
    </div>
  );
}
