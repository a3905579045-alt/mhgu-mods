# Newtype 武器配置

[操作与构建](README.md) · [实例名称与基础模型](#实例名称与基础模型) · [内建特性模块](#内建特性模块) · [字段结算](../../crates/equipment-newtype-core/src/weapon/mod.rs) · [双剑测试样例](tests/fixtures/weapons/dual_blades.yaml) · [扩展插件接入](../../crates/equipment-newtype-api/README.md)

## YAML 清单

每个内容包有一个入口文件，包含 `manifest` 和 `definitions`。编译器自动合并同名目录下一层的 `*.yaml` 文件。子文件直接写 `groups`、`equipment`、`recipes` 等表，无需重复包头或登记文件名。单文件清单也可以独立编译。

| 入口 | 入口中的定义 | 同名目录 |
| --- | --- | --- |
| [base.yaml](content/base.yaml) | 贝鲁纳赠装的穿戴和入箱顺序 | [14 把武器](content/base/weapons.yaml)、[五件防具](content/base/armor.yaml)和[六类护石及配方](../../docs/design/newtype-charms/recipes.md) |
| [armor.yaml](content/armor.yaml) | G 位防具 | [技能、孔位、系列奖励及 NPC 赠装对应配方](content/armor/) |
| [skills.yaml](content/skills.yaml) | 技能和装饰品 | [技能等级、单技能珠、复合珠及对应生产配方](content/skills/) |
| [weapons.yaml](content/weapons.yaml) | 两类弩共用的瞄准镜改装 | [轻弩部件](content/weapons/light_bowgun.yaml)、[重弩部件](content/weapons/heavy_bowgun.yaml)、[操虫棍换虫](content/weapons/insect_glaive.yaml) |

[打包脚本](package.py)在临时目录中复制清单，再由 [GU 表导入器](gu_weapons.py)按武器类型生成 `weapons/g_XX.yaml`，随上表的改装配方编译到 `weapons.ntc`。单独编译源码目录的 `weapons.yaml` 只包含手写内容。装备 ID 为 `g_文件号_型号行_原强化行`，同型号共用 `group`。例如 `g_0_111_1` 是阁螳螂大剑的直接生产节点，配方为 `make_g_0_111_1`。原强化行仅用于区分来源，武器实例没有等级。见[完整路线与孔级](../../docs/design/newtype-weapons.md)。

新增装备时，可在 [weapons/](content/weapons/) 增加同类武器的定义和配方。文件名只用于组织源码。类型由 `model` 决定，分组由 `group` 决定。同一个包的同一张表内，ID 必须唯一。合并后统一校验引用和派生关系，再生成一份 NTC v1。

独立装备包可以直接写 `stats: {skills: {attack_boost: 2}}`，统一引用技能包中的定义。技能 ID 在登记的内容合并后校验，不需要重复定义技能。正式护石随 `base.ntc` 编译，技能由 `skills.ntc` 提供。下文中的双剑、火龙轻弩和其他数值改造取自[测试清单](tests/fixtures/)，只用于演示格式和回归验证。

用缩进组织装备和配方，短映射和数组可写在一行。孔位、技能等级和素材编号用数字键，例如 `sockets: {1: 4, 2: 2}`。`path` 中的每一项都是字符串，例如 `[rows, "0"]`。特性 ID 含冒号时可加引号，例如 `"bowgun:ammo"`。用 `#` 写注释。

每件装备可以在 `definitions.equipment` 的型号定义中设置 `rarity`，取值为 1 到 11 的整数。省略时，原版使用本体模型所在表行的稀有度，引用 Classic 装备的扩展武器读取登记的稀有度，直接指定资源的扩展武器和无模型装备默认使用第 1 档。该字段只影响图标颜色，不写入实例或战斗属性。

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

引用 Classic 装备的注册武器还可用 `model.variant` 指定 SDK 定义中的零基行号，缺省为 0。多个节点共用同一装备 ID 时，联机与任务副本用该行识别武器。Newtype 的基础属性仍取当前节点，实例无需另存索引。

武器按 **手动幻化 → 实例基础模型 → 装备定义模型** 的顺序选择显示模型。`weapon_appearance` 只保存手动覆盖。选择「显示本体」会清除这项覆盖，保留[实例名称与基础模型](#实例名称与基础模型)。生产回调可从当前目录取得兼容模型对应的装备定义 ID，共用同一模型的多个节点只列一次。

### Classic 特效与战斗词条

引用 Classic 行即可带上该装备已登记的部件特效。例如 `model: {registered: true, kind: 17, row: 4353}` 会使用试作型穿龙棍的主副手模型与显示特效。直接指定 `resources` 时，即便使用相同编号，也不会匹配 Classic 特效。幻化后按当前显示的模型判断，无需额外开关。Newtype 单件装备的 `effects` 列表和动作插件自己的表现仍由各自的规则控制。

Newtype 配装不触发 Classic 的 `traits`。武器类别、编号、防具部位或系列相同也不会继承。用 `features` 声明专属能力，参见[褪色者](../tarnished/docs/implementation.md#newtype-内容与存档)。

### 直接指定模型资源

在单件装备的 `model` 旁边加 `resources`，即可自行选择 ARC 和网格，无需在 Classic 新增装备。省略整个 `resources` 时继续按上面的行号查询。两种来源能在同一份清单中混用，也能按原有类型规则互相套用外观。即使引用同一行，模型也可以不同。

插件可用 [`EquipmentManager::models()`](../../crates/mhgu-sdk/docs/equipment.md#已登记的模型资源) 查询或枚举已登记的私有和 Classic 模型。

以下片段分别放在对应装备定义内。路径为示例，需随内容提供实际资源。

```yaml
# 片手剑，沿用 GU 第 1 行的动作和挂点
model: {kind: 8, row: 1}
resources:
  archive: 'arc\newtype\demo'
  model: 'weapon\newtype\blade'
  offhand_model: 'weapon\newtype\shield'
```

```yaml
# 头部，男女模型和物理链共用一个 ARC
model: {kind: 1, row: 1}
resources:
  archive: 'arc\newtype\demo'
  model: 'player\newtype\helm_m'
  chain: 'player\newtype\cloth_m'
  female_model: 'player\newtype\helm_f'
  female_chain: 'player\newtype\cloth_f'
```

- **原生武器和防具**仍需一行可用的 GU 装备作为底装。防具的 `kind` 依次为头 1、胸 2、腕 3、腰 4、脚 5，并沿用底装的性别限制。只填 `model` 时男女共用。指定 `female_model` 后女性单独使用 `female_chain`，省略链时不挂链。护石没有模型。
- **独立近战武器**沿用 `model: {registered: true, kind: 17, row: 4353}` 这样的类型和[全局装备编号](../../docs/content-ids.md)。此例为已发布的试作型穿龙棍。新型号分配自己的编号。指定资源后只需对应武器类型、风格与必要的副手动作模板，无需同编号 Classic 装备或等级行。`variant` 仍标识对外公开的零基阶段。省略资源时仍检查原有 Classic 行和等级。
- **副手**在片手剑、长枪、太刀、铳枪、弓、双剑和盾斧上可单独填 `offhand_model`，不填保留 GU 副手。操虫棍副手仍由猎虫决定。独立类型未填副手时仅使用主手。
- **路径**相对 `romfs/nativeNX/`，用反斜杠分隔。每条最多 63 个 ASCII 字节，各段可含字母、数字、下划线及连字符。省略 `.arc`、`.mod` 和 `.chn`。归档路径以 `arc\` 开头。主包自带的 ARC 放在 `plugins/equipment-newtype/arc/newtype/` 下，例如 `demo.arc`。[打包脚本](package.py)和整合包会保留子目录。其他插件提供的归档可以直接引用。
- **回退**。缺少独立武器类型或必要模板时该型号不可用。加载网格失败时保留 GU 底装，试穿未就绪的独立模型可能暂不显示。模型句柄只在本次启动有效，存档和联机详情仍引用装备定义 ID。

## 装备分组与派生配方

武器和护石的每个阶段都是 `definitions.equipment` 中的一个完整定义。用稳定的装备 ID 引用节点。名称、罗马数字、稀有度和模型都可以重复。每个节点直接写出最终基础属性和特性，派生时不会叠加上一节点的属性。

- `definitions.groups` 用稳定 ID 定义分组。每件装备必填 `group`。行标题取 `name`，按 `order` 升序排列，默认 0，同序按组 ID 排列。不同组可以同名。同一组只能包含同类武器、护石或防具中的一类。
- `craft.equipment` 指定可以直接生产的节点。`derive.from` 和 `derive.into` 指向来源和目标装备 ID。只有派生配方会产生连线。同一节点可有多个来源，也可直接生产。来源必须是同类武器或同为护石，武器的 `registered` 和 `kind` 都要匹配。
- 同组节点沿一条链横排。分叉时给另一条路线单独分组。跨组连线也支持汇合，列号取最长前置路径。内容校验会拒绝循环、组内分叉和断开的同组路线。
- 防具以 `group` 排行，`slot` 排列头、身、腕、腰、脚。只有防具使用 `armor_growth` 和 `upgrade_armor`。例如 `{kind: upgrade_armor, equipment: rathalos_chest, level: 1}` 将这件胸甲从 Lv.1 强化到 Lv.2。套装件数仍取 `series.members`。
- `augment.group` 是每件装备独立保存的客制栏。例如同一把弩可同时改枪口和瞄准镜。这个字段和装备定义的 `group` 分别管理客制和工房行。

以下两款取自[输出与控制护石](content/base/charms_offense.yaml)，`attack_boost` 引用[正式技能清单](content/skills/offense.yaml)。

```yaml
groups:
  charm_attack_boost: {name: 攻击护石, order: 10}
equipment:
  charm_attack_boost_1:
    group: charm_attack_boost
    slot: charm
    name: 攻击护石Ⅰ
    rarity: 1
    stats: {skills: {attack_boost: 1}}
  charm_attack_boost_2:
    group: charm_attack_boost
    slot: charm
    name: 攻击护石Ⅱ
    rarity: 4
    stats: {skills: {attack_boost: 2}}
recipes:
  make_charm_attack_boost_1:
    cost: {money: 300, materials: {339: 1, 586: 3}}
    product: {kind: craft, equipment: charm_attack_boost_1}
  derive_charm_attack_boost_2:
    cost: {money: 2400, materials: {339: 2, 761: 2}}
    product: {kind: derive, from: charm_attack_boost_1, into: charm_attack_boost_2}
```

[铁制太刀与钢制太刀](tests/fixtures/weapons/long_sword.yaml)使用同样的结构。两把武器都能直接生产，另有 `{kind: derive, from: iron_ls, into: steel_ls}`。价格、解锁条件和路线只读 Newtype 配方。

派生时用目标节点和实例的全部 `modifiers` 重新结算整件装备。能一起生效的组全部保留。若有冲突，先带着 `equipment:affixes` 固有词缀校验目标，校验失败时拒绝派生。其余组按组 ID 顺序逐组尝试，无法生效的组自动撤销。每组的修改一起保留或一起撤销。随后按最终孔位检查镶嵌，只退回装不下的珠子。

例如铁制轻弩派生火龙轻弩时，速射和瞄准镜会保留。火龙轻弩没有散弹 1 的弹槽，解锁散弹 1 的客制会自动撤销。若原来的孔位还镶有珠子，右栏与确认框显示「自动撤销 1 组客制　退还 1 颗装饰品」。确认只消耗派生配方要求的费用和素材。自动撤销无需另配撤销配方，也不返还之前的客制花费。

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

[内建武器面板](src/features/mod.rs)使用本体及当前候选的特性。斧瓶显示瓶种和非零瓶值。弩按 GU 编号排列已启用的弹种，最多三列，内藏弹按槽位列在同页下方。速射与蹲射按特殊射击表行解析后对应到弹种。关闭的普通弹仓即使有速射记录也不进入弹表。弓的箭种与瓶种共用一页，读取试装后的蓄力段数。

人物状态总览按 X 直达武器专页。换装页选中远程武器栏按 ← 直达。试装、装备箱、武器树与商店可点详情中的青色入口，或按 X 后按 →。缺钱或缺料时仍可查看选中型号。

| 武器 | 摘要 | 专页 |
| --- | --- | --- |
| 轻弩、重弩 | 改造、可用弹种数和内藏弹种数 | 「弹种表」按行列出装填数、轻弩速射连发数或重弩蹲射装填数，内藏弹另列携带数 |
| 弓 | 曲射、各段箭种与等级、可用瓶种数 | 「蓄力箭种」区分最高可用段、未解锁和无此段，下方列出可用瓶种并标记强化瓶 |
| 铳枪 | 炮击类型与等级，例如「放射型 Lv.5」 | 两项已在摘要中显示，无附加页 |
| 狩猎笛 | 按本体三个音色槽的顺序显示彩色文字 | 「旋律表」按 GU 谱号排列，每页最多 8 条。按箭头从左到右吹奏，重复音也要吹。相同效果的不同吹法分别列出 |
| 操虫棍 | 当前猎虫名称与等级 | 「猎虫信息」列出当前猎虫、初始种、等级、力量、耐力、速度和五项属性等级。三条刻度各为 20 级 |

炮击等级和猎虫的等级、力量、耐力、速度都以 1 为起点，写入 GU 时各减一。猎虫的特殊成长行 13–15 在面板显示 Lv.8，16–18 显示 Lv.9。猎虫属性按火、水、雷、冰、龙排列，保留零值。旋律效果和猎虫名称取自 [GU 原生表](../../crates/mhgu-sdk/docs/equipment.md#狩猎笛与猎虫)，名称缺失时显示编号。音色表未就绪时显示旋律组编号。

[weapon-pages 用例](tests/weapon_pages.py)从本地 `$MHGU_ROMFS/nativeNX` 加载 `table/fueMusicData.fmt`、`table/fueMusicScData.fms`、`table/fueMusicInfData.fmi`、`table/insectData.isd` 和 `chS/table/` 下的 `fueMusicInfData_chS.gmd`、`insectData_chS.gmd`。用例对照原生函数筛出的谱号和每行吹奏顺序，并核对更换外观、客制炮击、换虫与速度客制后的显示。

扩展武器可在自己的插件内通过[专用面板接口](../../crates/equipment-newtype-api/README.md#武器专用面板)选择显示位置。使用特性 ID 区分武器，原生弓和穿龙棍可以共用类型编号 17。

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
| `insect_glaive:kinsect` | `base` 为初始虫种，`id` 为可客制的当前虫种，均取 1–31。固定虫种只填 `base`。`level` 取 1–18，`power`、`stamina`、`speed` 取 1–20。以上等级转为表行时减一。`elements` 为五个 0–36 的原生属性值，GU 选取最高两项 |

双剑主手和其他武器一样，在 `stats` 的 `element` 和 `ailment` 中合计最多填写一项。副手在 `dual_blades:offhand` 中选填一项。元素名为 `fire`、`water`、`thunder`、`ice`、`dragon`，异常名为 `poison`、`paralysis`、`sleep`、`blast`。两手即使用同一种属性也分别结算。

[铁制双剑](tests/fixtures/weapons/dual_blades.yaml)的主手为冰 12，副手为毒 10。以下片段列出基础面板和副手特性。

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

特殊射击表的行号与弹种编号不同。速射、蹲射和普通弹仓开关各自取 GU 原值。例如阁螳螂轻弩保留通常弹 2 的速射行，普通弹仓默认关闭。[火龙轻弩](tests/fixtures/weapons/light_bowgun.yaml) 的 `"bowgun:rapid": {rows: [2, 0, 0, 0, 0]}` 使用 GU 第 2 行，通常弹 2 三连发。四连发方案将 `[rows, "0"]` 改为第 3 行。撤销后恢复武器定义的第 2 行，装填数、枪口和瞄准镜各自保留。

## 弓

`bow:charge` 中 `arc` 为曲射类型 0–2，`levels` 为可用蓄力段数 2–4，`shots` 填四个 GU 箭种编码 1–20，未开段可用 0。技能「解放弓的蓄力阶段」只解锁已定义箭种的下一段。每五个编码为一组，依次是连射、扩散、贯穿和重射。

`bow:coating` 中 `bottles` 依次为强击 1、强击 2、属性强化 1、属性强化 2、接击、毒、麻痹、睡眠、减气、爆破、染色和炼金狩技瓶。0 不可用，1 可用，2 开启 GU 强化标志。具体效果仍由原版对该瓶的处理决定。

GU 通过 `0xDC9D4 → 0x11B2A4` 读取弓等级行从偏移 23 开始的瓶位。`0xDEE34` 将可用和强化写成标志 1 和 3，`0xE602C` 再叠加技能。离线回放核对了 12 个瓶位和接击瓶、毒瓶强化。前 11 种对应道具 208–218，末位名称按原表和道具 254 的文本推定，尚未在游戏中逐瓶射击确认。

## 按实例客制

客制配方使用 `kind: augment`。`equipment` 填型号 ID 时，同一包必须定义该装备。填 `{feature: "bowgun:mods", kind: 13}` 时，配方按特性和武器类型匹配。省略 `kind` 即可供拥有该特性的多个类型共用。

装备在 `features` 里直接填写参数，客制配方修改相应字段。特性可以据此提供动作、视图或属性修改。工房预览和实际穿戴使用相同的单件结算逻辑。

[褪色者](../tarnished/build/newtype.rs)在构建时为武器特性编译各节点的质变效果。战灰参数用于选择动作，质变参数决定攻击、会心、属性、斩味和孔位。实例保留选择，派生后由目标节点重新计算。[仿身泪滴](../tarnished/build/mimic.rs)复用[质变计算](../tarnished/build/infusions.rs)，在 16 类武器上使用独立的特性和客制组，弓的异常质变启用对应强化瓶，弩的属性和异常质变改变可用弹种。

枚举的 `values` 使用稳定标识。`labels` 可选，按标识提供界面文字，未提供时显示原值。例如 `{type: enum, values: [standard, heavy], labels: {standard: 标准, heavy: 厚重}}`。修改文字不改变存档、参数下标和队友资料。已发布的选项保持原顺序。

注册武器具有至少两组独立的枚举客制，且各组都用 `Override` 修改一个带标签的顶层枚举字段时，[菜单](src/menu/panels/workshop.rs)按配方的 `group` 分组，用特性字段的标签作为组名，并显示实例当前的枚举值。已安装项的撤销配方不带修改量，菜单从实例的 `modifiers[group]` 读取原选择。混合修改、缺少标签或只有一组时沿用原列表。

如果插件还登记了 [`ui::augment`](../../crates/equipment-newtype-api/README.md#特性事件与装备操作)，每个动作占一行，随后列出配方分组。此时单组枚举也会显示分组名，混合配方归入「客制方案」。只有插件动作的装备也可以进入客制。

有属性变化时，插件在构建脚本中调用 [`FeatureDefinition::bind`](../../crates/equipment-newtype-core/src/feature.rs)，传入本特性内的字段路径、整数值或枚举下标和一组 `Modifier`。字段须允许 `Override`。各特性先读取客制后的参数，核心再统一应用修改。特性效果和配装技能可以改变斩味等其他字段，不能改写已用于选择单件效果的参数。

按特性匹配的配方可以先于装备独立编译。没有匹配装备时仍校验特性、字段路径、操作权限和覆盖值。登记装备后再按具体型号校验组合，工房只对具有对应字段的实例提供选项。开放的内建整数字段接受 `Add` 和 `Override`，数组路径从 0 开始。下例是测试清单中的接击瓶客制。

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

同组替换，不同组并存。省略 `group` 时使用 `default` 组，组名不能留空或占用保留组 `equipment:affixes`。配方的 `modifiers` 是一组 `Modifier`。确认后，核心将整份列表写入实例的 `modifiers[group]`，按当前定义的基础值重新结算所有组。已应用的方案或不改变结果的操作不会再次扣款。[角色存档 v2](../../docs/design/equipment-newtype.md#既有装备的版本迁移)采用这种分组结构，配方与 NTC 仍用 v1。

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

## 实例名称与基础模型

名称和基础模型是通用实例属性。装备定义仍在顶层填写 `name` 和 `model`，实例通过分组的 `modifiers` 修改它们。下例是两条独立的修改量。

```yaml
- stat: name
  operations: [{op: SetString, value: "月隐"}]
- stat: model
  operations: [{op: SetString, value: "tonfa_trial_1"}]
```

- `Stat::Name` 的值是显示名称，最多 12 个 UTF-16 单元，不能全是空白或包含控制字符。清除赋值后沿用型号名。工房分组、装备 ID 和实例编号不变。
- `Stat::Model` 的值是可用模型所属的**装备定义 ID**。武器要求 `registered` 和 `kind` 都相同，防具要求部位相同，护石没有模型。只取显示模型和对应的外观表现，战斗参数、技能和动作仍取自本件装备的定义与客制。

例如[仿身泪滴·穿龙棍](../tarnished/README.md#仿身泪滴)生产时抽到试作型穿龙棍Ⅰ，后来赐名「月隐」。该件尚未手动幻化时，v2 存档中的实例可写成以下形式。

```json
{
  "id": 2,
  "equipment": "mimic_tonfa",
  "modifiers": {
    "tarnished:mimic.name": [
      {"stat": "name", "operations": [{"op": "SetString", "value": "月隐"}]}
    ],
    "tarnished:mimic.model": [
      {"stat": "model", "operations": [{"op": "SetString", "value": "tonfa_trial_1"}]}
    ]
  }
}
```

手动幻化时，实例多出 `weapon_appearance`，上面两组都保留。选「显示本体」后，显示模型回到 `tonfa_trial_1`。清除赐名仅移除 `tarnished:mimic.name` 组，基础模型和质变保留。队友的[公开配装](../../docs/design/equipment-newtype-network.md#公开配装协议-v1)以可选 `name` 显示名称，以 `appearance` 表示最终外观，`equipment` 始终是 `mimic_tonfa`。

### 字符串赋值与装备操作

`SetString` 必须是该条 `Modifier` 的唯一操作。同一阶段不得重复写入同一目标，也不能与数值操作混用。插件自有的[特性字段](../../docs/design/equipment-newtype.md#特性字段与修改权限)须显式允许 `operations: [SetString]`。枚举接受 `values` 中的标识，显示用的 `labels` 不参与匹配。普通字符串字段不能导出为四字节数值参数。

[装备操作页](../../docs/design/mhgu-ui.md#装备操作页)通过 `model.get("name")` 读取当前名称，通过 `model.get("base.name")` 读取型号名。插件的 `update` 返回 `Effect::SetString("name", Some(name))` 请求改名，传 `None` 只清除本特性的赋值。见[仿身泪滴的注册与实现](../tarnished/docs/implementation.md#仿身泪滴)。

[宿主](src/extensions.rs)按 `<特性 ID>.<属性键>` 分组，属性键为 `name`、`model` 或 `feature.<字段路径>`。`base.` 前缀只读。直接编辑不能覆盖其他来源的同一目标或整组客制。
