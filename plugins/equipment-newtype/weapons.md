# Newtype 武器配置

[操作与构建](README.md) · [内建特性模块](#内建特性模块) · [字段结算](../../crates/equipment-newtype-core/src/weapon/mod.rs) · [双剑样例](content/weapons/dual_blades.yaml) · [扩展插件接入](../../crates/equipment-newtype-api/README.md)

## YAML 清单

每个内容包有一个入口文件，包含 `manifest` 和 `definitions`。编译器自动合并同名目录下一层的 `*.yaml` 文件。子文件直接写 `groups`、`equipment`、`recipes` 等表，无需重复包头或登记文件名。单文件清单也可以独立编译。

| 入口 | 入口中的定义 | 同名目录 |
| --- | --- | --- |
| [base.yaml](content/base.yaml) | 初始配装 | [大剑](content/base/great_sword.yaml)、[防具和系列](content/base/armor.yaml)、[护石](content/base/charms.yaml)、[装饰品](content/base/decorations.yaml)、[技能](content/base/skills.yaml) |
| [weapons.yaml](content/weapons.yaml) | 锋利度和固有效果的共用客制 | [各类武器](content/weapons/)各自维护分组、节点、生产、派生与专属客制。[轻弩](content/weapons/light_bowgun.yaml)和[重弩](content/weapons/heavy_bowgun.yaml)复用[弩炮共用配方](content/weapons/bowgun.yaml) |

例如新增一条双剑派生，可直接编辑 [dual_blades.yaml](content/weapons/dual_blades.yaml)，也可在同目录新建 `.yaml` 文件。装备类型由 `model` 决定，分组由 `group` 决定。文件名只用于组织源码。同一包的同一张表内，ID 必须唯一。合并后统一校验引用和派生关系，再生成一份 NTC v1。

用缩进组织装备和配方，短映射和数组可写在一行。孔位、技能等级和素材编号用数字键，例如 `sockets: {1: 4, 2: 2}`。`path` 中的每一项都是字符串，例如 `[rows, "0"]`。特性 ID 含冒号时可加引号，例如 `"bowgun:ammo"`。用 `#` 写注释。

每件装备可以在 `definitions.equipment` 的型号定义中设置 `rarity`，取值为 1 到 11 的整数。省略时，原版使用本体模型所在表行的稀有度，扩展武器读取武器插件登记的稀有度，无模型的装备默认使用第 1 档。该字段只影响图标颜色，不写入实例或战斗属性。

每个型号在 `definitions.equipment` 中有稳定的 ID。武器使用 `slot: weapon`，按[统一属性表](../../docs/design/equipment-newtype.md#统一属性)填写 `stats`。普通孔在 `sockets` 中按编号填写 1–4 级，只有特殊限制或预留孔才需要 [`socket_rules`](../../docs/design/equipment-newtype.md#装饰品孔位)。

特性 ID 是 `features` 的键，字段直接写在对应对象内。例如 `"melee:sharpness": {curve: 12, level: 5}`。只用模板默认值时写 `{}`，例如 `"native:special": {}`。省略整个特性时，按该特性匹配的客制也不会出现。编辑清单后[重建所属插件](README.md#构建与安装)。两件同款武器共享定义，各自保留客制、镶珠和实例号。派生后只有选中的实例改用目标定义。

## 本体和外观

原生 `model.kind` 是 GU 装备类别，`row` 是该类的装备行。可用行由本地表和已注册的原生扩展行决定。多个节点可以共用同一模型。Newtype 将当前节点的面板写入一条私有 GU 表行，模型无 `level` 字段。

| GU 类别 | 武器 | GU 类别 | 武器 |
| --- | --- | --- | --- |
| 7 | 大剑 | 14 | 太刀 |
| 8 | 片手剑 | 15 | 斩斧 |
| 9 | 大锤 | 16 | 铳枪 |
| 10 | 长枪 | 17 | 弓 |
| 11 | 重弩 | 18 | 双剑 |
| 13 | 轻弩 | 19 | 狩猎笛 |
| 20 | 操虫棍 | 21 | 盾斧 |

`model.registered: true` 表示 SDK 注册的独立武器。此时 `kind` 指类型 ID，`row` 指装备 ID。例如 `{registered: true, kind: 17, row: 4353}` 是穿龙棍。只有注册标志和类别同时相同的武器才能互用外观。实际装备提供攻击、技能、属性、锋利度、弹表、猎虫、改造、专属资源参数和风格。武器外观只选择可见模型、颜色与明确标记为外观来源的视听表现。

## 装备分组与派生配方

武器和护石的每个阶段都是 `definitions.equipment` 中的一个完整定义。用稳定的装备 ID 引用节点。名称、罗马数字、稀有度和模型都可以重复。每个节点直接写出最终基础属性和特性，派生时不会叠加上一节点的属性。

- `definitions.groups` 用稳定 ID 定义分组。每件装备必填 `group`。行标题取 `name`，按 `order` 升序排列，默认 0，同序按组 ID 排列。不同组可以同名。同一组只能包含同类武器、护石或防具中的一类。
- `craft.equipment` 指定可以直接生产的节点。`derive.from` 和 `derive.into` 指向来源和目标装备 ID。只有派生配方会产生连线。同一节点可有多个来源，也可直接生产。来源必须是同类武器或同为护石，武器的 `registered` 和 `kind` 都要匹配。
- 同组节点沿一条链横排。分叉时给另一条路线单独分组。跨组连线也支持汇合，列号取最长前置路径。内容校验会拒绝循环、组内分叉和断开的同组路线。
- 防具以 `group` 排行，`slot` 排列头、身、腕、腰、脚。只有防具使用 `armor_growth` 和 `upgrade_armor`。例如 `{kind: upgrade_armor, equipment: rathalos_chest, level: 1}` 将这件胸甲从 Lv.1 强化到 Lv.2。套装件数仍取 `series.members`。
- `augment.group` 是每件装备独立保存的客制栏。例如同一把弩可同时改枪口和瞄准镜。这个字段和装备定义的 `group` 分别管理客制和工房行。

以下片段取自[护石清单](content/base/charms.yaml)，其中的 `attack_boost` 引用[技能清单](content/base/skills.yaml)。

```yaml
groups:
  charm_attack: {name: 攻击护石, order: 10}
equipment:
  attack_charm:
    group: charm_attack
    slot: charm
    name: 攻击护石Ⅰ
    stats: {skills: {attack_boost: 1}}
  attack_charm_ii:
    group: charm_attack
    slot: charm
    name: 攻击护石Ⅱ
    stats: {skills: {attack_boost: 2}}
recipes:
  make_attack_charm:
    cost: {money: 300, materials: {318: 3}}
    product: {kind: craft, equipment: attack_charm}
  derive_attack_charm_ii:
    cost: {money: 100, materials: {318: 2}}
    product: {kind: derive, from: attack_charm, into: attack_charm_ii}
```

[铁制太刀与钢制太刀](content/weapons/long_sword.yaml)使用同样的结构。两把武器都能直接生产，另有 `{kind: derive, from: iron_ls, into: steel_ls}`。扩展武器由各自插件的 `newtype.yaml` 声明派生。价格、解锁条件和路线只读 Newtype 配方。

派生时用目标节点重新结算整件装备。能一起生效的客制全部保留。若有不兼容的客制，按组 ID 顺序逐组尝试，无法生效的组自动撤销。每组的修改一起保留或一起撤销。随后按最终孔位检查镶嵌，只退回装不下的珠子。

例如铁制轻弩派生火龙轻弩时，速射和瞄准镜会保留。火龙轻弩没有散弹 1 的弹槽，解锁散弹 1 的客制会自动撤销。若原来的孔位还镶有珠子，右栏与确认框显示「自动撤销 1 组客制　退还 1 颗装饰品」。确认只消耗下表中的派生费用和素材。自动撤销无需另配撤销配方，也不返还之前的客制花费。

| 来源 | 目标 | 派生费用 |
| --- | --- | --- |
| 初始大剑 | 火龙大剑 | 200 z、铁矿石 ×2 |
| 铁制轻弩 | 火龙轻弩 | 300 z、铁矿石 ×2 |
| 其余 12 类铁制武器 | 同类钢制武器 | 180 z、铁矿石 ×1 |
| [试作型穿龙棍Ⅴ](../tonfa/newtype.yaml) | 死兆･加利Ⅰ | 748450 z、沿用目标生产素材 |
| [试作型磁斩锤－αⅤ](../magnet-spike/newtype.yaml) | 幻影神威Ⅰ | 28450 z、沿用目标生产素材 |
| [试作型爆速斧Ⅱ](../accel-axe/newtype.yaml) | 豪火爆速斧Ⅰ 或迅雷爆速斧Ⅰ | 100 z、回复药 ×1 |
| 试作型爆速斧Ⅲ | 霸玉･冰牙爆速斧Ⅰ | 100 z、回复药 ×1 |
| 豪火爆速斧Ⅱ 或迅雷爆速斧Ⅱ | 分别对应霸玉･极炎爆速斧Ⅰ 或霸玉･天翔爆速斧Ⅰ | 100 z、回复药 ×1 |

## 内建特性模块

清单在 `features` 中使用下表的 ID。[核心入口](../../crates/equipment-newtype-core/src/weapon/schema.rs)检查武器类别并绑定 v1 字段模板。一个功能可以共用多项特性的结算结果。例如弩炮的弹种表同时读取普通弹、内藏弹和速射或蹲射数据。

| 功能 | 特性 ID | 字段与结算 | 显示与 GU 写入 |
| --- | --- | --- | --- |
| 固有效果 | `native:special` | [核心](../../crates/equipment-newtype-core/src/weapon/special.rs) | [插件](src/features/special.rs) |
| 锋利度 | `melee:sharpness` | [核心](../../crates/equipment-newtype-core/src/weapon/sharpness.rs) | [插件](src/features/sharpness.rs) |
| 双剑副手 | `dual_blades:offhand` | [核心](../../crates/equipment-newtype-core/src/weapon/offhand.rs) | [插件](src/features/offhand.rs) |
| 铳枪炮击 | `gunlance:shelling` | [核心](../../crates/equipment-newtype-core/src/weapon/shelling.rs) | [插件](src/features/shelling.rs) |
| 斩斧与盾斧的瓶 | `switch_axe:phial`、`charge_blade:phial` | [核心](../../crates/equipment-newtype-core/src/weapon/phial.rs) | [插件](src/features/phial.rs) |
| 狩猎笛旋律 | `hunting_horn:melody` | [核心](../../crates/equipment-newtype-core/src/weapon/melody.rs) | [插件](src/features/melody.rs) |
| 猎虫 | `insect_glaive:kinsect` | [核心](../../crates/equipment-newtype-core/src/weapon/kinsect.rs) | [插件](src/features/kinsect.rs) |
| 弓 | `bow:charge`、`bow:coating` | [核心](../../crates/equipment-newtype-core/src/weapon/bow.rs) | [插件](src/features/bow.rs) |
| 弩炮 | `bowgun:ammo`、`bowgun:internal`、`bowgun:mods`、`bowgun:rapid`、`bowgun:siege` | [核心](../../crates/equipment-newtype-core/src/weapon/bowgun.rs) | [插件](src/features/bowgun.rs) |

## 武器面板

[内建武器面板](src/features/mod.rs)使用本体及当前候选的特性。斧瓶显示瓶种和非零瓶值。弩的普通弹按 GU 弹种编号排列，每页最多 16 行，内藏弹按配置槽位另起一页。速射与蹲射按特殊射击表行解析后对应到弹种。弓的箭种与瓶表使用同一份客制结果。没有对应数据时收起该页。

装备详情、人物状态、武器树和 X 打开的完整能力值共用以下摘要。按左右方向键翻到专页。

| 武器 | 摘要 | 专页 |
| --- | --- | --- |
| 铳枪 | 炮击类型与等级，例如「放射型 Lv.5」 | 两项已在摘要中显示，无附加页 |
| 狩猎笛 | 按本体三个音色槽的顺序显示彩色文字 | 「旋律表」按 GU 谱号排列，每页最多 8 条。按箭头从左到右吹奏，重复音也要吹。相同效果的不同吹法分别列出 |
| 操虫棍 | 当前猎虫名称与等级 | 「猎虫信息」列出当前猎虫、初始种、等级、力量、耐力、速度和五项属性等级。三条刻度各为 20 级 |

面板直接显示结算后的炮击等级和猎虫的等级、力量、耐力、速度。只有写入 GU 时才将这五项数值各减一。猎虫属性按火、水、雷、龙、冰排列，保留零值。旋律效果和猎虫名称取自 [GU 原生表](../../crates/mhgu-sdk/docs/equipment.md#狩猎笛与猎虫)，名称缺失时显示编号。音色表未就绪时显示旋律组编号。

[weapon-pages 用例](tests/weapon_pages.py)从本地 `$MHGU_ROMFS/nativeNX` 加载 `table/fueMusicData.fmt`、`table/fueMusicScData.fms`、`table/fueMusicInfData.fmi`、`table/insectData.isd` 和 `chS/table/` 下的 `fueMusicInfData_chS.gmd`、`insectData_chS.gmd`。用例对照原生函数筛出的谱号和每行吹奏顺序，并核对更换外观、客制炮击、换虫与速度客制后的显示。

扩展武器在自己的插件内通过[专用面板接口](../../crates/equipment-newtype-api/README.md#武器专用面板)选择显示位置。使用特性 ID 区分武器，原生弓和穿龙棍可以共用类型编号 17。

## 近战与固有能力

| 特性 | 字段与单位 |
| --- | --- |
| `native:special` | `skill` 取 0 无、1 近战回避磨刀、2 弩炮回避装填、3 狂龙双会心。`negative_affinity` 是双会心负值幅度，0 按 GU 类别取默认值，1–100 指定百分比。`named` 单独控制二名狩技槽加成，0 关闭、1 开启 |
| `melee:sharpness` | `curve` 为 GU 锋利度表 0–163，`level` 为基础等级 0–12。可填 `ends` 覆盖曲线，依次为红、橙、黄、绿、蓝、白、紫的累计终点，允许相等，末项为 450。省略或全零时使用 `curve`。匠沿用 GU 对当前等级的加成和 12 级上限 |
| `dual_blades:offhand` | 双剑可选的副手属性。填写一个元素或异常名，值为 1–32767 的整数。没有独立副手属性时省略整个特性 |
| `gunlance:shelling` | `type` 取 0 通常、1 扩散、2 放射，基础弹仓依次为 5、2、3 发。`level` 取 1–5，写入 GU 等级行时减一 |
| `switch_axe:phial` | `type` 取 0 强击、1 强属性、2 麻痹、3 灭龙、4 减气、5 毒。`value` 为瓶属性值，前两种通常填 0。需要切换附加属性时可将类型和值放在同一组 |
| `charge_blade:phial` | `type` 取 0 榴弹、1 强属性。`value` 默认为 0，强属性瓶使用本体元素 |
| `hunting_horn:melody` | `song` 为 GU 的 `fueMusicData` 行 0–49。原版据此读取三个音色和相应旋律 |
| `insect_glaive:kinsect` | `base` 为初始虫种，`id` 为当前虫种，均取 1–31。`level` 取 1–18，`power`、`stamina`、`speed` 取 1–20。以上等级转为表行时减一。`elements` 为五个 0–7 的属性等级，GU 选取最高两项 |

双剑主手和其他武器一样，在 `stats` 的 `element` 和 `ailment` 中合计最多填写一项。副手在 `dual_blades:offhand` 中选填一项。元素名为 `fire`、`water`、`thunder`、`ice`、`dragon`，异常名为 `poison`、`paralysis`、`sleep`、`blast`。两手即使用同一种属性也分别结算。

[铁制双剑](content/weapons/dual_blades.yaml)的主手为冰 12，副手为毒 10。以下片段列出基础面板和副手特性。

```yaml
stats:
  attack: 120
  affinity: 0
  element: {ice: 12}
  sockets: {1: 1}
features:
  "dual_blades:offhand": {poison: 10}
```

「副手毒 +8」的目标为 `{feature: "dual_blades:offhand", path: [poison]}`。所有副手带毒的双剑共用这一条客制配方。派生成钢制双剑后，副手毒按新基础值算为 18 + 8 = 26。若目标没有 `poison` 字段，派生时自动撤销该组。

GU 的 `0xDB984`、`0xDBA5C` 分别从私有装备行读取两手的种类和值。切换动作时，`0xE6890` 将最终面板的属性值复制给本次攻击。双剑的 `0x11BAD38` 遇到挂点 8 且装备有第二属性时，用 `0x2ACFB8` 读取副手。副手异常判定未触发时，该次命中不附加属性。

## 弩炮

| 特性 | 字段与单位 |
| --- | --- |
| `bowgun:ammo` | `deviation` 0–6，`reload_speed` 0–7，`recoil` 0–8，均按 GU 原始字段配置。`ammo` 使用[稳定弹种名](../../crates/equipment-newtype-core/src/weapon/bowgun.rs)或 `shell_0` 至 `shell_32`，不能用不同名称重复同一栏。每项有 `capacity` 1–99、`enabled` 0 或 1，默认 1。可以预留有弹仓、未解锁的弹种供技能或客制启用 |
| `bowgun:internal` | 五格内藏弹，`shell`、`carry`、`capacity` 均为五项数组。弹种 33–73，携带数 1–255，弹仓 1–99 且不超过携带数。空格使用 74 并将两个数量设为 0 |
| `bowgun:rapid` | 轻弩 `rows` 为五个 `rapidshotData` 行号，1–54 有效，0 留空。GU 据行号取得弹种、连发次数、威力、反动 |
| `bowgun:siege` | 重弩 `rows` 为五个 `squatshotData` 行号，1–73 有效，0 留空。GU 据行号取得弹种和蹲射装填数 |
| `bowgun:mods` | `barrel` 为 0 无部件、1 轻弩消音器或重弩盾牌、2 轻弩长枪管或重弩动力枪管。`scope` 为 0 或 1。枪管在单件攻击上增加向下取整的 5%，消音器由 GU 计算反动减一 |

特殊射击表的行号与弹种编号不同。对应弹种必须已经启用或列入内藏弹。[火龙轻弩](content/weapons/light_bowgun.yaml) 的 `"bowgun:rapid": {rows: [2, 0, 0, 0, 0]}` 使用 GU 第 2 行，通常弹 2 三连发。四连发方案将 `[rows, "0"]` 改为第 3 行。撤销后恢复武器定义的第 2 行，装填数、枪口和瞄准镜各自保留。

## 弓

`bow:charge` 中 `arc` 为曲射类型 0–2，`levels` 为可用蓄力段数 2–4，`shots` 填四个 GU 箭种编码 1–20，未开段可用 0。提供第四段箭种后，装填数技能可以按原版规则解锁。每五个编码为一组，依次是连射、扩散、贯穿和重射。

`bow:coating` 中 `bottles` 依次为强击 1、强击 2、属性强化 1、属性强化 2、接击、毒、麻痹、睡眠、减气、爆破、染色和炼金狩技瓶。0 不可用，1 可用，2 开启 GU 强化标志。具体效果仍由原版对该瓶的处理决定。

GU 通过 `0xDC9D4 → 0x11B2A4` 读取弓等级行从偏移 23 开始的瓶位。`0xDEE34` 将可用和强化写成标志 1 和 3，`0xE602C` 再叠加技能。离线回放核对了 12 个瓶位和接击瓶、毒瓶强化。前 11 种对应道具 208–218，末位名称按原表和道具 254 的文本推定，尚未在游戏中逐瓶射击确认。

## 按实例客制

`augment` 配方的 `equipment` 可以是具体型号 ID，也可以是 `{feature: "...", kind: 13}`，其中 `kind` 可省略。后者只匹配已有特性和数值路径的装备。内建开放的整数字段接受 `Add`、`Override`，数组路径从 0 开始。下例只改接击瓶。

```yaml
name: 强化接击瓶
cost: {money: 110}
product:
  kind: augment
  equipment: {feature: "bow:coating"}
  group: close
  modifiers:
    - stat: {feature: "bow:coating", path: [bottles, "4"]}
      operations: [{op: Override, value: 2}]
```

同组替换，不同组并存。省略 `group` 时使用 `default` 组。实例只在 `tuning` 中保存各组当前生效的操作，重新结算时沿用装备定义的基础值。已应用的方案或不改变结果的操作不会再次扣款。

撤销配方使用相同的组和空 `modifiers`。免费配方省略 `cost`，收费时照常填写金额和素材。例如下面的配方只撤销速射客制。

```yaml
name: 速射
product:
  kind: augment
  equipment: {feature: "bowgun:rapid"}
  group: rapid
  modifiers: []
```

工房将同一实例、同一组中与已保存 `modifiers` 一致的方案标为「已客制」。选中它时用该组的撤销配方计算预览和费用，确认后执行撤销。未提供撤销配方时该项置暗。内容更新后若原方案已移除，仍可使用保留的对应撤销配方。客制选项按组 ID 和配方 ID 排列。方案名称原样显示，操作名由当前状态决定。
