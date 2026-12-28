[中文](#zh) · [English](#en) · [Echo Atelier](../../README.md)

<a id="zh"></a>

# 小维插件指南

Echo Atelier 的可选插件把用户主动授权的角色面板整理为只读数据，供 Windows 客户端使用。它不会登录游戏、读取游戏内存或修改角色与装备，也不会替用户切换当前账号。

启用后，客户端会增加三项能力：

- **角色属性总览**：根据已同步的角色面板展示属性总体情况。
- **动态换装比较**：分别试算新声骸放入可比较槽位后的变化，优先比较同 COST 位置，并展示声骸分、双暴与共鸣效率估计。
- **角色模态同步**：让支持多模态的角色的评分分支跟随面板；必要时仍可在客户端切换分支。

## 环境要求

- Echo Atelier v0.1.0。
- 已安装并运行的 gscore 与 `XutheringWavesUID` 小维插件。
- 一台可从桌面端访问的 HTTPS 服务。
- 由服务维护者安装并启用 Echo Atelier 配套插件。

## 安装与启用

1. 将仓库中的 `gscore-plugin/EchoAtelier` 安装到你的 gscore 插件目录。
2. 在 gscore 数据目录下创建 `EchoAtelier/config.json`，可参考同目录的 `config.example.json`。至少设置 `"enabled": true`；其余配置可按服务规模调整。
3. 重新启动一次 gscore，使插件路由和群聊命令生效。
4. 打开 Echo Atelier 的“面板同步”，填写 gscore 的 HTTPS 根地址，然后点击“发起群聊配对”。

插件只在配置存在且启用时加载。客户端与服务端版本不一致或插件未启用时，“面板同步”会保持未连接状态，离线核心功能仍可正常使用。

## 群聊配对

1. 桌面端会显示一条类似 `ww绑定桌面 EA-123456` 的命令，其中配对码由服务端临时生成。
2. 由发起配对的人在三分钟内，在同一个机器人的群聊中发送这条命令。
3. 默认使用该用户当前绑定的鸣潮账号，并检查该账号的登录状态。也可在命令后附上自己已绑定的完整 UID 或唯一的 UID 尾号，选择另一个账号。
4. 配对成功后，返回桌面端刷新快照。

配对码只能使用一次。请核对配对结果，切勿代他人发送配对命令。指定账号不会切换群聊中的当前账号；用户也不能通过该接口读取其他账号的数据。

## 刷新、断开与解绑

- **一键刷新快照**：重新读取小维已保存的面板数据。
- **断开并清除本机缓存**：让当前 Windows 客户端停止使用已连接的面板。
- **`ww解绑桌面`**：在群聊中撤销该用户在本机器人下的全部桌面授权；已连接的客户端会立即失去访问权限。

桌面端的本地断开适合更换电脑或隐私清理；群内解绑用于撤销服务端权限。

## 数据范围与安全

- 授权只覆盖配对时选择、且属于发起者本人的鸣潮账号；不同用户的数据互相隔离。
- 返回的数据只包含展示角色、武器、声骸、槽位、主副词条和面板计算所需字段。
- 群聊只用于确认配对或解绑，不会发布桌面端的访问令牌、验证码或其他私有数据。
- 动态换装比较不会写回游戏或小维快照。结果中的双暴与共鸣效率按已识别面板估算；被动和条件增益会单独说明。
- 请只连接你信任的 HTTPS 服务，不要把配对命令转发给他人。

## 常见问题

**桌面端提示服务不可用**

确认填写的是 HTTPS 根地址，不含路径或查询参数，并确认服务可从桌面端访问。

**群聊提示账号未绑定或登录状态不正确**

先用 `XutheringWavesUID` 的现有命令确认账号绑定与登录状态，再发起新的配对。

**同步成功但没有某些角色**

小维需要先刷新该账号的角色面板数据。部分角色也可能尚未包含在当前客户端规则中。

**提示快照不可用**

在群聊中刷新对应的角色面板数据，然后回到桌面端重试。客户端不会用过期快照补造结果。



<a id="en"></a>

# Plugin Guide

The optional Echo Atelier plugin turns a character panel that the user explicitly authorizes into read-only data for the Windows client. It does not log in to the game, read game memory, change characters or gear, or switch the active account.

When enabled, it adds three client capabilities:

- **Character attribute overview:** summarizes attributes from the synchronized character panel.
- **Dynamic swap comparison:** evaluates a new Echo in each comparable slot, preferring the same-COST position, and reports Echo score, Crit, and Energy Regeneration estimates.
- **Character mode synchronization:** lets a multi-mode character's scoring branch follow the mode saved in the panel. You can still choose a branch in the client when needed.

## Requirements

- Echo Atelier v0.1.0.
- A running gscore installation with the `XutheringWavesUID` plugin.
- An HTTPS service reachable from the desktop client.
- The companion Echo Atelier plugin installed and enabled by the service owner.

## Install and enable

1. Install `gscore-plugin/EchoAtelier` from this repository in your gscore plugin directory.
2. In the gscore data directory, create `EchoAtelier/config.json`. Use the bundled `config.example.json` as a starting point. At minimum, set `"enabled": true`. Adjust the remaining limits to suit your service.
3. Restart gscore once so that the plugin routes and group-chat commands are loaded.
4. Open **Panel sync** in Echo Atelier, enter the HTTPS root URL of your gscore service, and select **Start group pairing**.

The plugin loads only when its configuration exists and enables it. If the plugin is disabled or the client and service do not match, panel sync remains disconnected while the offline core continues to work.

## Group pairing

1. The client shows a temporary command such as `ww绑定桌面 EA-123456`; the pairing code is generated for that request.
2. The person who started pairing sends the command in the same bot's group chat within three minutes.
3. Pairing uses that user's currently bound Wuthering Waves account and checks its login status by default. You may append your own full UID or a unique UID suffix to choose another account you already bound.
4. After approval, return to the client and refresh the snapshot.

Each code is single-use. Check the paired account and never send a pairing command on behalf of another user. Choosing an account does not change the group's active account, and the service does not allow one user to query another user's account.

## Refresh, disconnect, and revoke

- **Refresh snapshot** reads the panel data already saved by `XutheringWavesUID`.
- **Disconnect and clear local cache** stops this Windows client from using the connected panel.
- Send `ww解绑桌面` in the group to revoke all desktop access that the user granted through that bot. Connected clients lose access immediately.

Use local disconnect when changing computers or clearing a client. Use the group command to revoke access on the service.

## Data scope and safety

- Access is limited to the Wuthering Waves account selected by the initiator and already bound to that user. Different users stay isolated.
- Responses contain only the character, weapon, Echo, slot, stat, and panel fields needed for the feature.
- Group chat confirms pairing or revocation. It does not publish the desktop access token, verification values, or other private data.
- Swap comparisons never alter the game or the `XutheringWavesUID` snapshot. Crit and Energy Regeneration figures are estimates based on the recognized panel; passive and conditional effects are identified separately.
- Connect only to an HTTPS service you trust, and do not forward your pairing command.

## Troubleshooting

**The client says the service is unavailable**

Check that the HTTPS root URL has no path or query string and that the service is reachable from the desktop.

**The bot says the account is not bound or not logged in**

Use the existing `XutheringWavesUID` commands to confirm the account binding and login status, then start a new pairing request.

**Sync works, but some characters are missing**

Refresh that account's character panel data in `XutheringWavesUID` first. The current client rules may also not yet include some characters.

**The snapshot is unavailable**

Refresh the corresponding character panel data in the group, then retry in the desktop client. The client does not fabricate results from an expired snapshot.
