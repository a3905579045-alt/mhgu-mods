# Classic 与 Newtype 混队

[装备设计](equipment-newtype.md#在装备箱切换系统) · [游戏内操作](../../plugins/equipment-newtype/README.md#联机与队友装备) · [队友资料界面](mhgu-ui.md#数据视图与操作) · [SDK 联机实现](../../plugins/mhgu-sdk-runtime/docs/network.md#私有配装与队友详情)

每名猎人独立选择装备系统。房主和队员使用同一套规则。进房、后加入、回包和出发沿用 GU 流程，无需探测插件、增加握手或等待全员确认。现已通过[成品回放和本机回环](#离线观察)，跨设备联机和完整任务往返仍待实测。

## 一份资料发给所有人

GU 的装备资料始终完整。Newtype 另把一份可选的只读快照附在同一条消息末尾。以本机保留 Classic 大剑、Newtype 穿戴重弩并改成 6 发弹仓为例。

| 查看者 | 看到的内容 |
| --- | --- |
| 装备本人 | 重弩、实际弹仓和当前效果。切回 Classic 后恢复原来的大剑 |
| 使用 GU 详情的队友 | 重弩本体、GU 改造和总攻防。GU 弹表可能与实际值不同 |
| 安装了 Newtype、收到可读快照的队友 | 还可查看实际的 6 发弹仓、外观、镶嵌、静态属性和技能。查看者自己使用 Classic 也能打开 |

清单依然由 YAML 编译成 NTC v1，角色仍使用 JSON + Zstd v1。武器和护石按派生节点识别，只有防具带强化等级。无需增加清单字段或存档数据。

## 职责边界

- [核心](../../crates/equipment-newtype-core/src/profile.rs)从已提交的配装取值，负责快照编解码。它不接触房间、网络和猎人地址。
- [Newtype 插件](../../plugins/equipment-newtype/src/lib.rs)提交 [GU 投影](../../plugins/equipment-newtype/src/game.rs)和可选详情，复用[内建特性](../../plugins/equipment-newtype/src/features)绘制[队友页](../../plugins/equipment-newtype/src/menu/panels/paint/peer.rs)。只缓存当前查看的一份资料。
- [SDK 装备会话](../../crates/mhgu-sdk/docs/equipment.md#可选装备会话)在现有单一提供方注册中以 `register_online` 显式启用联机能力。通过注册描述符 `size` 读取附加回调，保留 `EquipmentSessionV3` 函数表。普通注册沿用原有行为。
- [SDK 装备资料](../../plugins/mhgu-sdk-runtime/src/weapon/profile.rs)管理 GU 收发、武器身份、槽位和出发交接。[通用附加块](../../plugins/mhgu-sdk-runtime/src/weapon/profile/public.rs)只校验标记和长度，把原始字节与同一条 GU 消息里的猎人资料一起交给查看方。SDK 不依赖 Newtype 的数据结构或规则。

## 发送与接收

### 生效与编辑

[个人投影](../../plugins/mhgu-sdk-runtime/src/weapon/projection.rs)在村庄、集会所和普通任务生效。[猎人创建](../../plugins/mhgu-sdk-runtime/src/weapon/quest_equipment.rs)核对真实本机槽位与装备来源。本机可以是任意槽，显式预约的模拟猎人优先。其他玩家、试穿、猎猫和固定斗技配装不使用本机投影。

[菜单](../../plugins/equipment-newtype/src/menu.rs)先处理 `BLOCKED` 和 `QUEST_READY`。村庄及准备前的集会所允许编辑，联机必须同时满足 `ONLINE` 与 `HUB`。进退房、切换角色或准备出发时取消旧确认，保存期间沿用原有限制。

### 提交与通知

[装备交易](../../crates/equipment-newtype-core/src/session.rs)可能先试绑、再扣费、失败后恢复旧投影。SDK 在读档或菜单回调返回后才采集公开资料。期间若有回包请求，仍使用上一次提交的配装。仅当已发布的投影、风格或附加字节改变时，才在联机中调用 `0x22E474` 设置 GU 更新标记。GU 的 `0x225FA0` 在允许发送时合并更新。

只改同一重弩的弹仓也会更新。预览、取消、失败回滚、改组合名和未穿戴的库存操作不改变公开内容。绘制和战斗回调不发送资料。

### GU 资料

1. 广播和单发沿用 `0x227D68 → 0x275A30 → 0x202640 / 0x202764`。收到请求时 `0x202894` 经相同的单发入口回复一次，保留 GU 的回包位。
2. 先从已提交的投影构造临时 `cEquip`，再解析武器身份与风格。沿用本机记录的角色资料，重写七个部位、风格、狩技、SP、弩炮改造和猎虫参数。清空不适用的参数和原珠子。防具外观使用 GU 外观行，武器外观不替换本体。独立武器、注册风格、`WID2` 与 `WCM2` 使用已有的 [SDK 编码](../../plugins/mhgu-sdk-runtime/docs/network.md#联机同步)。
3. 由 GU 在同一副本重算总攻击和总防御。发送无需现存猎人，副本随发送返回而释放。个人七槽保持原样。切回 Classic 后恢复原生来源，不带旧详情。
4. 接收时由 GU 确定来源槽。只有 `0x274400` 实际写入相同管理器、来源槽和装备地址时，才一起替换身份与详情。被原流程拒绝的整包不改变现有资料。正常更新缺少有效详情时清掉旧内容。

## 任务与生命周期

| 时机 | 行为 |
| --- | --- |
| 进房、后加入、重连 | 由 GU 交换完整资料。装备可先于模型到达，模型就绪后再核对猎人归属 |
| 准备与出发 | 本机锁定最后一次有效提交。GU 在 `0x27745C → 0x26E600` 复制队友穿戴时同时冻结本次资料。即使出发时没有详情，也不补读后来的房间更新 |
| 任务与重建 | 本人使用私有副本。队友页只读出发资料，固定斗技配装沿用 GU 页面。模型重建失败时回到可用的 GU 装备并保留存档偏好 |
| 返回、失败或放弃 | 结束战斗订阅和临时效果，重新使用房间资料。取消准备后允许编辑 |
| 离开、同槽换人、重置 | `0x2776D4` 和 `0x273BE0` 清理对应的房间、出发记录和打开的队友页。销毁单个猎人只释放当次绑定 |

每位玩家为自己的猎人运行条件技能和系列效果。收到资料、重复派发和查看队友都不会再次结算。动作、位置、命中与怪物控制权沿用原有同步入口。缺少独立武器插件时使用 [SDK 回退](../../plugins/mhgu-sdk-runtime/docs/network.md#装备与模型就绪)，装备资料不提供动作或模型。

### 队友的道具与旋律

GU 在受益人一侧执行部分共享动作。出发时由 [Newtype](../../plugins/equipment-newtype/src/skills/mod.rs) 从已有快照的 `skills` 读取道具共享、食菇和旋律等级，复用本机数值表，交给 [SDK](../../plugins/mhgu-sdk-runtime/src/weapon/profile/public.rs) 随任务槽冻结。没有新增消息或独立同步计时器。

- 广域化沿用 GU 的同区派发和目标筛选。只有实际使用道具才检查施用者的共享能力、距离与比例。演奏使用演奏者的持续时间和回复增幅，再由受术者结算自己的回复量。
- 安装同一套插件的 Classic 玩家也能接收。任务中不跟随房间配装更新。无有效快照、离房、来源换人、固定斗技配装或模拟猎人，均保留 GU 的原处理。只有原版游戏的客户端无法还原这些扩展效果。

## 可选的队友详情

### 公开配装协议 v1

`EquipmentSnapshot` 用带字段名的 CBOR 编码，压缩为一个带校验和、无外部字典的 Zstd Fastest 帧。广播、单发与自动回包复用已发布的字节。

| 字段 | 来源 |
| --- | --- |
| `equipment` | 以 `Slot` 为键，只列非空部位。每件包含本体 `equipment`、可选 `appearance` 和防具的 `armor_level` |
| 单件 `stats`、`sockets` | 强化、词缀和客制后的[结构化属性](../../crates/equipment-newtype-core/src/content/base_stats.rs)。`stats.sockets` 给出孔位等级，`sockets` 给出各孔已装珠子的定义键 |
| 单件 `features` | 特性版本和已解析字段。武器使用全套结算后的 `weapon_features`，其他部位使用单件结果。双剑副手、弓瓶、蓄力段和普通弹仓已包含适用的技能效果 |
| `base_offhand` | 双剑副手数值受配装影响时，另带单件原值。单件页显示装备本身，总览显示两手的配装结果 |
| `sharpness_limit` | 有锋利度的武器发送实际可用点数，已计入「匠」。接收端沿原曲线绘制，不另加等级 |
| 整套 `stats` | 已结算的静态配装，不含食事或临时效果。GU 消息中的总攻防另由原生流程读取 |
| `skills`、`series` | 技能生效等级和系列件数。接收端不重新结算奖励 |

省略空的技能、系列、特性和镶嵌表。快照不含实例号、角色身份、库存、组合、预览、操作、脚本、路径或指针。

### 消息格式与回退

| 偏移 | 内容 |
| --- | --- |
| 0–3 | ASCII `NTL` 后接版本字节 `0x01` |
| 4–5 | 小端 `u16`，只计后续压缩帧字节数 |
| 6 起 | 一个完整的 Zstd 帧 |

原生编码完成后按实际游标与容量判断。GU 1.4 的 `0xBBABF4` 提供 2,048 字节缓冲区。超出剩余预算就只发原生资料。接收只认本条消息剩余字节，版本未知、长度不符、截断、校验或结构错误都回到 GU 页面。详情的解压窗口上限为 128 KiB，输出上限为 8 KiB。协议不另设分片、重传、握手或轮询。

[成员列表](../../plugins/mhgu-sdk-runtime/src/weapon/projection/status_menu.rs)沿用 GU 的选人、随从和返回操作。顶栏显示 GU 猎人名（`0x62E258` 读取 `cEquip + 1300` 的 32 字节姓名）。[能力值](mhgu-ui.md#能力值)按对方已确认的配装显示攻防、武器特性与五项耐性。下方的狩猎风格、狩技和 SP 与姓名一起取自[已接收的 GU 资料](../../plugins/mhgu-sdk-runtime/docs/network.md#私有配装与队友详情)，不占用附加块。任务中使用出发时的记录。

狩技名沿用 `0x62FB78` 的本地化消息表查询，不受查看者解锁进度限制。缺少扩展风格时保留风格编号和可确认的槽位。打开队友面板时解码详情，空闲帧复用画面。出发时另解析一次共享效果。已知特性先按本地模板验证。缺定义时保留可确认的属性和定义键，跳过无法解释的专页。换人、退出、切回 Classic 或失去有效详情后撤下原画面。

## 离线观察

按[回放环境](../../plugins/equipment-newtype/README.md#离线回放)准备 SDK、Newtype、极之型大剑和磁斩锤的成品，以及 GU 狩技表和本地化文本。测试使用合成角色和内存文件。额外装备来自[测试清单](../../plugins/equipment-newtype/tests/fixtures/)或回放期间的内存登记，技能回放使用[正式珠子](../../plugins/equipment-newtype/content/skills/)。

```sh
python3 -B plugins/equipment-newtype/tests/inspect_room_profile.py
python3 -B plugins/equipment-newtype/tests/verify_world.py party sharing weapon
python3 -B plugins/equipment-newtype/tests/verify_newtype.py --case scenes
python3 -B plugins/mhgu-sdk-runtime/tests/verify_weapon_profiles.py
```

[成品双端回放](../../plugins/equipment-newtype/tests/inspect_room_profile.py)执行 GU 的原生编码、[可靠队列与重组](../../plugins/equipment-newtype/tests/room_transport.py)、派发及成员列表。下表为合成角色的整条消息字节数。首次启用后只发送当前穿戴的六件贝鲁纳装备，箱内 13 把武器留在本机。GU 读完原有 630 字节后仍可派发下一条。实际预算依据游标计算。

| 样例 | 字节数 |
| --- | ---: |
| Classic | 630 |
| 贝鲁纳大剑和五件贝鲁纳防具 | 931 |
| 贝鲁纳大剑和装有夺气·攻击珠、攻击珠Ⅱ、匠珠的测试头盔 | 943 |
| 魔法神灯、长枪管、瞄准镜、贝鲁纳轻弩外观、五件贝鲁纳防具和三颗珠子 | 1,369 |
| 单件测试重弩，4 发或 6 发 | 1,018 |
| 同一重弩，6 发、盾牌、瞄准镜和外观 | 1,045 |
| 上述重弩与五件测试防具，镶 15 颗正式珠子，共 19 项技能 | 1,518 |
| 测试双剑与五件防具，镶冰结珠、毒珠和匠珠 | 1,074 |
| 改装轻弩 | 1,018 |
| 换虫后的操虫棍 | 935 |

GU 1.4 在 `0xCD37CC` 按最多 192 字节入队，`0xCD3B10` 生成数据报，`0xCD4548` 重组，超过 1 KiB 时 `0xCD4CF8` 扩容。回放用 900 字节的数据报预算，检查到 2,048 字节的消息均逐字节还原、只派发一次。

[广域化回放](../../plugins/equipment-newtype/tests/world_sharing.py)验证五档效果、范围、跨区、随从和接收端缺少配装详情时的回退。[旋律回放](../../plugins/equipment-newtype/tests/world_weapon.py)执行 `0x2038AC → 0x20B788 → 0x278460`。Classic、吹笛名人 Lv1 和 Lv2 的样例旋律持续 7200、7920、8640 刻。随从分别回复 10、11、12 点，有体力回复量上升 Lv3 的猎人分别回复 13、14、15 点。出发后更换房间配装不会改变本次任务的结果。另用合成注册记录检查了专用武器零槽、16 位风格编号和六种原生风格的槽数。

用四个独立 ARM 实例和 MHGURecomp 的四个 RyuLDN 客户端做过本机回环。测试服仅监听本机。Classic 房主请求资料，Newtype、仅 SDK、原版队员分别回复。房主能查看队员的强袭三槽、15 颗珠子和 19 项技能。切到 Newtype 后，房主发送双剑，队员看到单件冰 12、毒 10，整套冰 15、毒 11，以及炼金风格的两个 SP 标记。仅取消其中一项 SP 后，队员的面板随之更新。队员切回 Classic 后恢复原生详情。角色、部分表、界面与网络调度使用测试夹具。

## 混队验收

- 已回放广播、单发、请求回包、无猎人的首包、普通武器与注册武器、双刀主副属性、镶嵌、系列、改装与撤销、原生与扩展风格、空槽、狩技换位及单独变更 SP、预览取消、超预算、缺定义、损坏帧、查看对象切换、离开与同槽复用。任务复制覆盖四个槽位以及出发后房间资料变化。另核对过 Classic 高编号大剑切至贝鲁纳大剑再切回，两端均按 60000、1、60000 解析。
- 跨设备仍需核对真实建房、后加入、重连、任务完成、失败及放弃。重点检查双方模型和动作、技能只结算一次、装备与存档隔离，以及 Switch 上的帧耗和内存。
