# Klash

> ChromeGo 的现代化桌面版：**保留原版系统代理（一键 VPN）服务**，并新增 **TUN 模式（全局虚拟网卡接管）**。
> 内核使用 mihomo（Clash.Meta），TUN 依赖 wintun 驱动。

## 为什么是 Klash

原版 ChromeGo 是一堆 `.cmd` 脚本 + 各协议内核的绿色包，靠命令行选择线路、拉起带代理参数的 Chrome。
Klash 把这些能力收进一个桌面客户端：

| 能力 | 原版 ChromeGo | Klash |
| --- | --- | --- |
| 系统代理 | `--proxy-server` 启动 Chrome | 写入系统代理 + 可选自动拉起 Chrome（原行为保留） |
| TUN | 无 | 新增 TUN 模块（wintun 虚拟网卡 + 自动路由 + DNS 劫持） |
| 节点切换 | 改 config 文件 | 代理组可视化切换、单点/整组延迟测速 |
| 配置来源 | 手动跑 `ip_Update/*.bat` | 界面一键「云端节点更新 IP1~IP6」，并支持导入订阅 |
| 日志 | 控制台窗口 | 内置日志面板 |

## 功能

- **两种运行模式**
  - 系统代理：内核监听 `127.0.0.1:7890`，写入 Windows 系统代理，可选自动打开内置浏览器（沿用 ChromeGo 的 `Browser/chrome.exe` + `chrome-user-data`）。
  - TUN 模式：创建 wintun 虚拟网卡，`auto-route` 接管全部流量，需要管理员权限（客户端会请求 UAC 提权）。
- **代理管理**：规则 / 全局 / 直连切换，代理组选点，节点延迟测速。
- **配置管理**：导入 Clash 订阅链接、更新订阅、启用/删除本地配置，云端 IP1~IP6 更新源沿用原版。
- **实时数据**：上下行速率曲线、活动连接数、运行时长、内核版本。
- **安全退出**：关闭或断开时结束内核并还原系统代理（注册表备份恢复）。

## 目录结构

```
Klash/
├─ src/                  React UI（侧边栏 / 仪表盘 / 代理 / 配置 / 日志 / 设置）
├─ src-tauri/            Rust 后端（内核进程管理、系统代理、TUN、配置生成、控制器 API）
├─ runtime/core/         内核与驱动：mihomo.exe、wintun.dll、Country.mmdb、GeoSite.dat（不入库）
├─ runtime/work/         生成的 config.yaml、日志、系统代理备份（不入库）
├─ profiles/             节点配置（*.yaml）
├─ Browser/              可选：内置 Chrome（从 ChromeGo 复制）
└─ scripts/              运行时资源获取、构建脚本
```

## 快速开始（绿色版）

1. 准备运行时资源（二选一）：
   ```powershell
   # 方式 A：从官方 Release 下载
   powershell -ExecutionPolicy Bypass -File scripts/fetch-runtime.ps1
   # 方式 B：从本机 ChromeGo 复制
   powershell -ExecutionPolicy Bypass -File scripts/copy-from-chromego.ps1
   ```
2. 把节点配置放到 `profiles/default.yaml`（或界面里导入订阅）。
3. 启动 `Klash.exe`：
   - 「系统代理」：普通权限即可；
   - 「TUN 模式」：首启会请求管理员权限。
4. 可选：把 ChromeGo 的 `Browser/chrome.exe` 复制到 `Klash/Browser/`，连接后会自动用内置浏览器打开。

## 开发

```bash
npm install
npm run tauri:dev      # 开发调试
npm run tauri:build    # 打包（--no-bundle，输出 src-tauri/target/release/klash.exe）
```

> 发布版必须通过 `tauri build`（或 `cargo build --release --features custom-protocol`）构建，
> 否则不会内嵌前端产物，程序会去连开发服务器。
> 一键脚本：`powershell -ExecutionPolicy Bypass -File scripts/build.ps1`，产物会复制为根目录 `Klash.exe`。

## TUN 模块说明

- 驱动：`wintun.dll`（0.14.1，x86，与 32 位内核匹配），放在 `runtime/core/`，启动时自动同步到工作目录。
- 配置：Klash 会在生成的工作配置里注入
  ```yaml
  tun:
    enable: true
    stack: gvisor      # 可在设置里换成 system / mixed
    auto-route: true
    auto-detect-interface: true
    dns-hijack: ["any:53", "tcp://any:53"]
  ```
- 关闭 TUN 或退出 Klash 时会结束内核，虚拟网卡与路由由内核自动撤销。

## 说明

- UI 布局参考了 clash-verge-rev 的信息架构（侧边栏 + 状态环 + 代理组卡片），但代码为独立实现，配色与组件风格做了差异化处理。
- **与其它代理软件共存**：Klash 的系统代理模式会写入 Windows 系统代理（并备份原值，断开时还原）。如果本机同时运行 Clash Verge 等工具，两者会争夺系统代理，建议只保留一个在「系统代理」模式，另一个用 TUN 或关闭。
- **TUN 偶发失败**：若提示「虚拟网卡未能创建」，通常是上一次异常退出残留了 wintun 网卡，重启网络适配器或重启电脑即可恢复。
- 仅用于个人学习与网络连通性研究，请遵守所在地区法律法规。
