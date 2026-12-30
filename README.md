<div align="right">

[简体中文](README.md) · [English](README_EN.md) · [插件指南](gscore-plugin/EchoAtelier/README.md) · [更新日志](https://github.com/DDjian/wuwa-echo-atelier/releases)

</div>

<p align="center"><img src="docs/images/logo.svg" width="128" alt="Echo Atelier logo"></p>
<h1 align="center">声骸工坊 · Echo Atelier</h1>

<p align="center">
  <img alt="GPL-3.0" src="https://img.shields.io/badge/License-GPL--3.0-blue.svg">
  <img alt="Rust + Tauri v2" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-v2-24c8db.svg">
  <img alt="Windows" src="https://img.shields.io/badge/platform-Windows-0078d4.svg">
</p>

声骸工坊是一个面向 Windows 的《鸣潮》声骸评分与强化预测工具。它可以离线评分、浏览角色配装与套装、进行手工验算并预报胚子潜力，也可以通过只读画面识别，在游戏内的声骸装配和强化界面旁显示清晰的评分浮层。

约 90% 的核心功能开箱即用，无需登录或部署服务端。连接可选的 gscore 小维插件后，可以进一步使用角色属性总览、基于完整面板的五槽位换装比较，以及角色模态同步。

## 界面

| 角色与配装 | 游戏内评分总览 |
| --- | --- |
| ![角色与配装界面](docs/images/desktop-roles.png) | ![游戏内评分总览](docs/images/ingame-overview.png) |

| 游戏内换装对比 | 游戏内强化预测 |
| --- | --- |
| ![游戏内换装对比](docs/images/ingame-swap.png) | ![游戏内强化预测](docs/images/ingame-enhance.png) |

![面板同步](docs/images/panel-sync.png)

## 功能对比

| 功能 | 离线核心 | 可选 gscore 小维插件 |
| --- | :---: | :---: |
| 单件声骸评分、配装与套装浏览 | ✓ | ✓ |
| 手工验算与强化潜力预报 | ✓ | ✓ |
| 仅在鸣潮前台时识别并显示的本地 OCR 浮层 | ✓ | ✓ |
| 角色属性总览 | — | ✓ |
| 五槽位动态换装比较，以及双暴和共鸣效率变化估计 | — | ✓ |
| 多模态角色的模态与评分分支随面板同步 | — | ✓ |

离线核心不需要登录，也不需要连接插件。可选插件只读取用户主动授权的本地面板快照；换装比较中的被动与条件增益会单独说明，不会被当作已经发生的实际伤害提升。

## 下载与开始使用

1. 前往 [Releases](https://github.com/DDjian/wuwa-echo-atelier/releases/latest) 下载 `EchoAtelier-v0.1.1-windows-x64.zip`。
2. 解压整个 `EchoAtelier-v0.1.1/` 文件夹，保留其中的模型和依赖文件。
3. 双击 `EchoAtelier.exe`，然后进入《鸣潮》。如果启动客户端时游戏正在前台，客户端会自动最小化。

运行环境为 Windows 10/11 x64，并需要 Microsoft Edge WebView2 Runtime。

## 使用方式

- **离线核心**：打开“角色”或“套装”浏览建议与效果；“手工验算”可自由调整角色、套装、COST、主副属性并查看评分。
- **实时识别**：打开“实时识别”，切回游戏。客户端只处理前台、未最小化的《鸣潮》画面，离开装配或强化页面后浮层会自动隐藏。强化页会忽略未解锁词条旁的移动背景。若已识别声骸但无法确定套装，请用快捷键选择评分角色，或先打开该声骸的装配详情。
- **快速选角**：默认快捷键为 `Alt+E`，仅在《鸣潮》或声骸工坊位于前台时可用。用方向键移动、`Enter` 选择并锁定、`Esc` 取消。快捷键可在“设置与更新”中重新录制。
- **可选面板同步**：安装并启用 [gscore 小维插件](gscore-plugin/EchoAtelier/README.md)，在客户端“面板同步”中完成群聊配对。接入步骤与注意事项见[插件指南](gscore-plugin/EchoAtelier/README.md)。

## 便携数据

没有安装器，也不需要把程序放到固定位置。以下便携数据保存在 `EchoAtelier.exe` 所在目录：

- `desktop_settings.json`：快速选角快捷键。
- `user_patch.json`：显示、目标、收藏和角色分支等客户端偏好。
- `previous.json`：上一份可恢复的客户端偏好。
- `verified.json`：已校验的数据版本记录。
- `preview.log`：本地识别与绘制状态记录。

移动或备份时请保留整个文件夹，不要只复制可执行文件。

规则更新只下载数据，不替换程序。客户端按设置中的顺序查询公开镜像，检查 Ed25519 签名、有效期和版本，再校验规则包的大小与 SHA-256。可关闭所有来源，或切换回上一可信版或内置规则。

## 安全与准确性

声骸工坊通过 Windows Graphics Capture 读取当前可见的《鸣潮》窗口，并在本机完成 OCR。它不读取游戏内存、不修改游戏文件，也不发送键盘或鼠标输入；快捷键只用于控制声骸工坊自身。游戏规则和反作弊判定仍以运营方为准。

界面识别面向 16:9、中文界面的装配、强化和角色面板。OCR 结果可能受分辨率、缩放、遮挡和界面更新影响；重要结论可在“手工验算”中复核。强化预报基于公开词条概率和当前角色模板，是条件概率估算，不代表官方保证。

## 构建

需要 Node.js、Rust、Windows MSVC 工具链及 `x86_64-pc-windows-msvc` 目标，以及 Python。请在仓库根目录依次执行：

```sh
npm ci
npm run build
cargo build --locked --release --target x86_64-pc-windows-msvc -p wuwa-echo-v2
python package.py --bundle
```

前两条命令构建前端，第三条命令构建 Windows 客户端，最后一条命令把程序、本地 OCR 模型和运行依赖整理为可发布压缩包。

## 参与贡献

欢迎提交问题、界面文案修正、角色数据核对和兼容性反馈。提交新角色或新配装时，请附上可复核的规则来源与适用条件；涉及识别布局时，请说明游戏语言、显示比例和窗口尺寸。

发布前请确认贡献不包含账号标识、个人路径、截图中的私人信息或未经授权的资源。

## 鸣谢

感谢 [Loping151/XutheringWavesUID](https://github.com/Loping151/XutheringWavesUID)、[Loping151/ScoreEcho](https://github.com/Loping151/ScoreEcho)、[tyql688](https://github.com/tyql688)（WutheringWavesUID 原作者）、[IceHe/wuwa-score](https://github.com/IceHe/wuwa-score)、[ok-oldking/ok-wuthering-waves](https://github.com/ok-oldking/ok-wuthering-waves)、PaddleOCR、OnnxOCR 与 Resource Han Rounded。

## 许可

本项目以 [GPL-3.0](LICENSE) 发布。第三方组件与资源的许可说明见 [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)。
