# equipment-newtype-core

[装备设计](../../docs/design/equipment-newtype.md) · [插件与回放](../../plugins/equipment-newtype/README.md) · [随包清单](../../plugins/equipment-newtype/content/)

宿主工具与 ARM 插件共用定义、校验和结算代码。默认启用的 `compiler` 特性供宿主把 YAML 清单编译为 NTC v1。游戏插件通过 `default-features = false` 使用 `no_std + alloc` 核心，只读取编译包。

- [清单编译器](src/pack/compiler.rs)通过 `Pack::compile_file` 读取入口及同名目录中的 YAML，每个包合并后只校验一次。`Pack::compile` 接收内存中的完整 YAML 文档。两种入口共用相同的模板绑定和 NTC v1 编码。
- [配装结算](src/loadout.rs)的 `Snapshot::level(id)` 返回封顶后的有效等级。[武器技能](src/loadout/weapon.rs)按现有主副手、弓瓶、蓄力段和弩弹仓结算，不改变装备实例。内容包可以引用其他包提供的技能，先在单包校验名称和数值，再由 `Registry::bind` 接管各包的定义并核对所有引用，避免在绑定时复制整份目录。
- [内容](src/content.rs)定义装备、孔位、珠子、技能、系列和配方。普通装备可只提供基础面板。仅防具使用 `armor_growth`，第一个元素是 Lv.2 相对基础值的累计变化。
- [特性模板](src/feature.rs)在绑定时校验整项特性并补齐默认值。`Field::allows` 用 [`OperationKind`](src/stat.rs) 检查[字段权限](../../docs/design/equipment-newtype.md#特性字段与修改权限)。配方匹配、读取与写回共用路径规则。结算后只校验改动字段的最终值，武器组合约束仍由 `Weapon::resolve` 检查。
- 装备与装饰品的 [`stats` 读写](src/content/base_stats.rs)共用[清单格式](../../docs/design/equipment-newtype.md#统一属性)，编译后统一为 `Stats`。普通孔按稳定编号填写 1–4 级，特殊范围、类别限制和预留孔使用 [`socket_rules`](../../docs/design/equipment-newtype.md#装饰品孔位)。[基础属性测试](tests/base_stats.rs)覆盖 YAML 清单编译、NTC v1 往返、孔位强化与客制。
- [武器结算](src/weapon/mod.rs)只读取本体及当前候选的特性。每个功能模块定义 ID、字段范围、默认值、组合校验和结算类型。[模板入口](src/weapon/schema.rs)按 ID 选择适用的武器和字段，只为清单用到的内建特性建立模板。
- `Weapon` 分开保存固有效果、锋利度、副手属性和扩展参数。`WeaponKind` 表示当前武器的专属数据，炮击、斧瓶、旋律、猎虫、弓和弩炮各有自己的字段。主手属性仍来自 `Stats`。例如[弩炮](src/weapon/bowgun.rs)用空槽、已配置但未解锁、可用三种状态保留弹仓信息。显示与 GU 写入见[插件的同名模块](../../plugins/equipment-newtype/src/features/bowgun.rs)，字段与客制示例见[武器配置](../../plugins/equipment-newtype/weapons.md)。
- [单件结算](src/content.rs)先应用实例操作和客制。各[特性](src/feature.rs)读取自己的当前参数，需要改动面板时返回 `Modifier`，由核心合并结算。编译结果留在装备目录，单件面板与联机快照只携带当前参数和结算值。枚举的 `Override` 使用零基下标，快照保留 `values` 中的稳定标识，`labels` 只在界面显示。独立类型的 `model.variant` 标记公开阶段，引用 Classic 时也指定 SDK 源行。可选的 [`resources`](../../plugins/equipment-newtype/weapons.md#直接指定模型资源) 跟随装备定义编入 NTC，运行时解析出的句柄不参与序列化。
- [数值](src/stat.rs)按阶段分组。先加算，合并有理数倍率后向零取整，再加算。显式覆盖和删除互斥，技能和孔位只允许合法操作。具体顺序与改版示例见[流程测试](tests/flow.rs)。
- [配装](src/loadout.rs)只计算穿戴实例及请求查看的面板。每个会话缓存至多 128 个单件面板，按实例 ID、定义、防具强化等级和分组 `modifiers` 区分。单件面板缓存结算后的武器，整套配装有技能或效果改动武器特性时才重新解析。镶嵌和手动幻化独立处理。[战斗](src/battle.rs)预先计算持刀与收刀属性，按事件索引派发。
- [角色会话](src/session.rs)的预览只保存本次修改。确认时核对会话令牌、场景、进度和库存。由 `World` 负责 GU 模型、狩技、扣料和失败恢复。取消、切换角色或场景变更会使旧令牌失效。
- [角色档 v2](src/character.rs)按 ID 保存实例、解放的孔位及配装引用。[压缩](src/save.rs)使用一个带校验和的标准 Zstd 数据帧，前面可带一个[选人预览帧](src/save/preview.rs)。整个文件和解码窗口各限 2 MiB，完整 JSON 上限为 8 MiB。格式版本与[按命名空间记录的迁移进度](src/migration.rs)分开保存。
- 正文与选人摘要共用[格式升级入口](src/save/upgrade.rs)。读取 v1 时，旧词缀数组移入 `modifiers["equipment:affixes"]`，原有客制组保留组名和操作。保留组冲突、格式混用或未知版本会使读取失败。选人只转换摘要副本，正式保存写入 v2。插件私有数据原样保留。
- 选人只读 Zstd 可跳过帧和末尾四字节，核对摘要、文件长度、正文校验值和猎人身份。用当前定义还原穿戴和外观，独立副本仅返回只读快照。正式读档只信完整 JSON。缺少摘要时在下次正常保存补齐，摘要超过 16 KiB 或整档放不下时省略。[格式与恢复](../../docs/design/equipment-newtype.md#读档与选人预览)
- [NTC v1](src/pack.rs)的 24 字节文件头依次为 `NTC\x01`、包信息长度、定义偏移、定义长度和 XXH64。三个 32 位整数及校验值使用小端序。校验范围从头部结束到文件结束。两个区段为带字段名的 CBOR，定义区按四字节对齐。单包上限为 4 MiB。编译时省略重复的内建模板，加载时根据特性 ID 和版本绑定。扩展模板留在各自 NTC 中。模板版本不符时拒绝计算相关实例，保留其存档记录。

## 交易边界

[命令预览](src/session/plan.rs)读取当前库存，仅生成修改清单。工房在[配方处理](src/session/plan/smithy.rs)中校验派生来源、防具等级、素材与客制组，并将不适配的珠子计入同一次返还。[试穿](src/session/fitting.rs)和[配装组合查询](src/session/presets.rs)不提交修改。只有 `Session::confirm` 持有可修改的 `World`，负责重新核对、应用和失败回滚。

`World::forge_cost` 默认返回原配方费用。工房显示和预览共用这一报价，确认时按 `Preview::cost()` 复核并扣款。报价变化时由调用方取消旧预览。零费用、零素材的配方跳过扣费，照常检查前置、等级和容量。出售仍以原始清单为准。

直接生产装备确认成功后，入库前调用一次 `World::on_craft(catalog, item)`。默认实现不改动实例。回调发生在扣费后，宿主应在副本上完成初始化并用 `catalog.panel` 校验，失败时保留原件。预览、取消、扣费失败、赠装、制珠、派生、强化和读档都不会调用它。

## 实例词条与字符串

`Instance.modifiers` 按来源保存非空操作组。工房配方省略组名时使用 `default`，替换或撤销时整组处理。`equipment:affixes` 保留给固有词缀。各组在同一阶段结算。

用 `Command::SetString { item, group, stat, value }` 预览并确认单项赋值。`Some` 写入，`None` 清除对应组。写入和清除都要校验目标，备用装备也要重新结算并退还不适配的珠子。初始化时可直接用 `item.set_text(group, stat, value)`。空白组名、保留组、非法值或归属冲突返回 `false`，原数据不变。只有独占该目标的一条 `SetString` 可以由同组改写或清除。模板权限和模型可用性由目录校验。见[分组与生产回归](tests/flow/modifiers.rs)。

| 目标 | 取值与读取 |
| --- | --- |
| `Stat::Name` | `character::valid_name` 要求非空白、无控制字符、最多 12 个 UTF-16 码元。`Catalog::name(item)` 优先取实例名，`Catalog::equipment_name(key)` 取定义名，缺失时返回 ID。两者都返回借用的字符串 |
| `Stat::Model` | 同部位且有可用模型的装备定义 ID。武器还须匹配注册类别和武器类型，护石不支持。显示顺序为手动幻化、实例模型、装备定义。战斗身份与面板属性始终取自本体 |
| `Stat::Feature(key)` | 目标路径必须存在且明确授权 `SetString`。字符串按模板校验，枚举使用稳定标识。同一阶段内不能重复赋值或混用数值操作 |

`item.text(&stat)` 只读取实例上的字符串赋值。`Panel.name` 和 `Panel.model` 仅保存实例覆盖值，未设置时为 `None`，两者均不进入数值结算。

## 首次启用与赠装

[基础清单](../../plugins/equipment-newtype/content/base.yaml)用 `definitions.starter` 声明两份有序的装备 ID 列表。下面只列出一部分赠装。

```yaml
definitions:
  starter:
    equipped: [bherna_great_sword, bherna_head]
    box: [bherna_long_sword, bherna_bow]
```

只有一个包可以声明 [`Starter`](src/content.rs)。两个列表都引用同包的装备定义，ID 不得重复，合计最多 10,000 件。部位取自 `equipment` 的 `slot`。`equipped` 必须穿戴一把武器，每个部位最多一件。`box` 可放多件同部位装备，没有备用装备时可以省略 `box`。

首次切换到 Newtype 时，[预览](src/session.rs)按 `equipped`、`box` 的顺序从 1 分配实例号，只穿戴第一份列表。确认成功后才保留实例和穿戴栏。取消、激活失败、重复提交、切回 Classic 再进入或重新读档都不会多发。贝鲁纳大剑和五件防具默认穿戴，另 13 把武器入箱。赠装不参与 G 位生产和派生，不扣钱或素材。

## 角色外观与组合

在村庄或准备出发前的集会所（含联机）调用 `Session::preview(command, world)`。用 `Preview::snapshot()` 显示候选配装，`Preview::edited(id)` 读取本次编辑的实例。确认时提交同一个 `Preview`，取消调用 `Session::cancel()`。每次新预览都会使旧令牌失效。

工房可以用 `Session::fitting_snapshot(&preview, world)` 临时穿上候选装备，查看尚未生产或放在库存里的实例。试穿沿用其余已穿戴部件与角色防具幻化。试穿和穿戴共用换装规则，按目标武器和风格的可用槽数保留兼容狩技，清空失效槽及对应的 SP。确认生产或客制时只提交原来的修改，试穿不会触发额外换装，令牌失效后不能再次读取候选。

防具生产表按装备 `group` 和部位排列，系列效果单独读取 `series.members`。`Session::inspect_armor(recipe, world)` 与 `Session::inspect_armor_set(recipes, world)` 可在缺料时试穿单件或整组多件防具，只在预览中移除对应部位的幻化。两者均不创建或替换交易令牌。生产仍须预览并确认 `Command::Forge`。

| 操作 | 保存与读取 |
| --- | --- |
| `Command::Unequip(id)` | 只移除当前穿戴中与实例 ID 匹配的防具或护石。保留实例、镶嵌、部位幻化与已登记组合。武器和未穿戴的实例不能卸下 |
| `Command::ArmorAppearances(looks)` | 一次替换 `Save.armor_appearances`。键限头、身、腕、腰、脚，值为同部位装备定义 ID。省略部位清除手动幻化，空表全部清除。换装、强化或暂时空出部位时保留选择 |
| `Command::WeaponAppearance { item, definition }` | 按实例 ID 写入 `Instance.weapon_appearance`。仅接受同类外观，`None` 只清除手动幻化。可单独设置备用武器 |
| `Command::Appearance { slot, definition }` | 单部位入口。防具修改角色对应部位，武器修改当前穿戴的实例。护石不接受外观 |
| `Command::Style { style, arts, sp }` | `Outfit.style` 保存 16 位风格编号。`World::weapon_style` 按武器本体校验并返回风格编号和狩技槽数。换同类武器保留风格，跨类型时只保留可共用的 GU 风格。默认值 0 在原版武器上表示公会，在扩展武器上解析为该类型登记的风格 |
| `Command::Remember(name)` | 追加当前实际穿戴、风格、狩技、SP 和镶嵌方案。同名组合可并存，按列表索引区分。组合只引用实例，既不保存外观也不占有珠子 |
| `Command::OverwritePreset { index, name }` | 用当前穿戴、风格、狩技、SP 和镶嵌覆盖指定索引的装备组合；`name` 省略时保留原名称 |
| `Command::RenamePreset { index, name }` | 仅修改指定装备组合的名称，不改变其配装与镶嵌 |
| `Command::DeletePreset(index)` | 删除指定装备组合 |
| `Command::ClearSockets(target)` | 卸下单件装备（`Some(id)`）或当前全部已穿戴装备（`None`）上的装饰品并退回库存 |
| `Command::SellEquipment(id)` | 出售未穿戴的装备实例，退还镶珠并更新或清理引用该装备的组合。与装饰品共用钱包上限 |
| `Command::Apply(index)` | 先按目标实例的当前面板跳过不适配的镶嵌，`Preview::skipped_decorations()` 给出数量。只允许调用空闲库存和这些目标实例上可卸下的珠子。仍缺珠时保持原状 |

`Session::preset_snapshot(index)` 可查看缺珠方案，`Session::missing_decorations(index)` 返回各缺货 ID 和数量。两者只读，不产生或替换确认令牌。预览和套用均读取当前角色防具幻化和目标武器自己的最新外观。用 `Snapshot::appearance(slot)` 查询已穿戴部位的外观 ID，返回 `None` 表示显示本体。`Snapshot.definitions` 按部位记录候选装备定义 ID，包括试穿且尚未入库的装备。技能来源记录部位及孔位，界面根据同一份快照查名称和系列成员。实际型号取自 `equipment_models`，显示型号取自 `models`。

每件防具只提供一个固定的 `model`。同部位的装备各有独立 ID、名称、配方、成长和客制。α、β 仅是样例名称的一部分。战斗系列由 `series.members` 指定。只统计实际穿戴的五个防具部位。按 `Series::active(count)` 取达到的最高门槛，高档奖励完整覆盖低档。快照的 `counts` 记录件数，`set_level(id)` 返回已达到的档数。v1 联机资料仍只携带件数。

`Save.armor_presets` 是角色自己保存的幻化组合。未保存组合时省略该空列表。每条 `ArmorPreset` 只记录名称和选定的防具外观 ID。缺省部位跟随本体。读取时保留缺少内容包的组合，选用时检查部件，不会静默删去缺失部位。

- `Command::SaveArmorPreset { index, preset }` 保存当前搭配的副本。`None` 追加新组合，`Some(i)` 按索引改名或覆盖。保存时校验名称、持有情况和部位。
- `Command::DeleteArmorPreset(i)` 删除指定记录。保存、覆盖和删除均不影响已应用的外观。
- 选用组合只更新界面草稿。确认应用时提交 `Command::ArmorAppearances`。装备组合、武器外观和幻化组合分别保存。

## 装备树和防具强化

[EquipmentTree](src/view/tree.rs) 将武器和护石按装备 ID 去重。`Product::Craft` 提供直接生产入口，`Product::Derive { from, into }` 建立有向边，允许多种费用或来源。最长前置路径决定列号。同行节点使用同一 `group`，按派生顺序排成一条链。跨组路线可分叉或汇合。按 `(order, group ID)` 排行，同组前后节点优先。图中没有防具。

`Instance::new(id, equipment, slot)` 仅为防具初始化 `armor_level = Some(1)`。`Product::UpgradeArmor` 校验来源防具和当前等级，保留装备 ID。武器和护石只保存当前节点的装备 ID。计算单件面板时才应用该件防具的强化值。

`Session::inspect_node(equipment, source, world)` 为缺料或缺前置的节点提供只读试穿。选择来源时按实例 ID 绑定。实际生产、派生和防具强化统一走 `Command::Forge`。试穿和交易共用目标节点的结算规则，保留实例 ID 和手动幻化。优先保留全部词条组，若整件装备无法结算，先验证目标定义和固有词缀，失败则中止。其余组按组 ID 顺序逐组恢复。最终孔位决定哪些珠子需要退还。`Preview::removed_groups()` 返回自动撤销的组数，`Preview::returned()` 列出退回的珠子。确认派生时只收派生费用，取消或失败不改动原件。参见[分组与派生配方](../../plugins/equipment-newtype/weapons.md#装备分组与派生配方)与[装备树测试](tests/equipment_tree.rs)。

[`view::Row`](src/view.rs) 在比较特性时分别保存标签、原值和新值。`view::rows` 将原始字段路径交给标签和值的格式化函数，工房可直接分列绘制。单行展示由 `Display` 格式化。

## 装饰品与共用金钱

`Decoration.color` 是可选的 RGB 三元组，三个分量取 0–255。散珠和镶入孔位后的珠体共用同一配色，未填写时按珠子等级取默认色。

`Save.decorations` 只保存数量为正的空闲珠子。已镶嵌的珠子只存在于 `Instance.sockets`，换下装备不会返还。选珠时对库存调用 `Catalog::fits(item, panel, socket, jewel)`，按孔级和类别过滤。取下使用 `Command::Socket` 的 `jewel: None`。

`Session::open` 在显式迁移后、恢复穿戴前，检查所有已镶珠的实例。按强化和客制后的面板退还不再适配的珠子，退珠只记入下一次正常保存。缺少定义时保留该件装备的全部镶嵌。组合的缺珠检查、预览和套用在实例副本上过滤同样的孔位，跳过的请求不增减库存。见[孔位更新回归](tests/flow/sockets.rs)。

1. 库存页读取 `Decoration.name` 和单价 `sell_price`，单价为零或未配置时不能出售。用 `Command::SellDecoration { jewel, quantity }` 预览，确认框显示 `Preview::proceeds()`。金额为 `u32`，数量必须大于零且不得超过空闲库存，总价乘法溢出时拒绝。
2. 装备和装饰品共用 `World::sale_capacity()`。预览和确认都取售价与钱包剩余额度的较小值。确认时复核库存和入账金额。
3. 入账金额大于零时先调用 `World::check_credit`，再由 `World::credit` 一次写入。钱包已满时跳过写入，确认后仍按所选数量扣珠。取消或失败时保留库存和金钱。

## 技能与系列说明

技能显示名读取 `Skill.name`，当前说明读取 `skill.levels[&level.active].description`。有效等级和贡献来源取自当前或候选 `Snapshot.skills`。系列按 `Series.name`、`Snapshot.counts` 和 `Series.bonuses` 的件数门槛显示 `Bonus.name` 与 `Bonus.description`。单件详情可读取未达标档位的说明，整套和队友面板只显示当前生效的一档。

[防具结算](src/loadout/armor.rs)按王座实际件数处理「墟城」。只有五件时，装备、护石和珠子提供的同名普通技能合并后未满级才加 1 级，来源记在系列上。三件及以上的「黄金织甲」在普通技能结算后把每项低于 10 的属性耐性补到 10。两档都通过系列奖励赋予 GU 技能 23，免疫防御力下降。单件面板保留各自原值。

红盔按当前防御分档增加攻击，战斗中只补防御变化产生的差额。煌黑龙取五项耐性的正值之和，为已有元素增加 3 至 10 点。主手、副手与独立属性弹共用这一计算。

火龙大剑和拔属珠都在 `stats.skills` 中提供 1 级 `draw_element`，合计上限 3 级。「拔刀术【属性】」按最终等级绑定一次。拔刀后 5 秒内，属性伤害分别提高 10%、20%、30%，提前收刀立即结束。物理伤害、异常积蓄和面板保持原值。光纹跟随外观。

`Battle::advance` 按 GU 的 60 Hz 时间单位累计 `while.after_draw.seconds`，5 秒对应 300 单位。重复拔刀通知与模型重绑不重置时间。`element_damage_bonus` 以整数百分比提供给命中结算，定时条件不能修改缓存面板。外观不能提供战斗加成。

测试清单中的匠珠与匠珠Ⅱ使用 GU 技能 84、83，由原版 `0xE1EEC` 在基础锋利度等级上加 1、2，最高 12 级。七色累计终点仍由武器客制提供。

## 队友只读配装

[EquipmentSnapshot](src/profile.rs) 从一次已提交的 `Session` 取当前穿戴、外观、单件与整套属性、镶嵌、已结算特性、技能等级和系列件数。实例号只用于本机查找，预览、仓库、钱和角色标识不进入快照。解码与查看均不创建角色会话或执行技能。

[公开配装 v1](../../docs/design/equipment-newtype-network.md#公开配装协议-v1) 使用带字段名的 CBOR 和单个校验和 Zstd 帧。与 [JSON 存档](src/save.rs)共用[压缩代码](src/frame.rs)，两者的窗口与输出限制独立。

## 离线验收

从仓库根目录运行核心测试，或用 `nt03` 等编号筛选[流程用例](tests/flow.rs)。默认测试直接检查[贝鲁纳赠装与客制](tests/flow/starter.rs)、[264 款护石与分支成本](tests/flow/charms.rs)、[正式技能、366 条制珠配方和镶嵌](tests/flow/skills.rs)。独立的[测试清单](../../plugins/equipment-newtype/tests/fixtures/)保留测试专用初始装备、装备树和外部特性样例。

```sh
cargo test --offline --manifest-path crates/equipment-newtype-core/Cargo.toml
cargo test --offline --manifest-path crates/equipment-newtype-core/Cargo.toml --test flow nt03
cargo test --offline --manifest-path crates/equipment-newtype-core/Cargo.toml --test flow starter
```

单独编译 [YAML 清单](../../plugins/equipment-newtype/weapons.md#yaml-清单)时，输出目录须已存在。源码中的 `weapons.yaml` 和同名目录只提供客制配方。

```sh
cargo run --manifest-path crates/equipment-newtype-core/Cargo.toml --example compile -- plugins/equipment-newtype/content/base.yaml dist/base.ntc
cargo run --manifest-path crates/equipment-newtype-core/Cargo.toml --example compile -- plugins/equipment-newtype/content/skills.yaml dist/skills.ntc
cargo run --manifest-path crates/equipment-newtype-core/Cargo.toml --example compile -- plugins/equipment-newtype/content/weapons.yaml dist/customizations.ntc
```

[插件打包脚本](../../plugins/equipment-newtype/package.py)用本地 GU 资源生成 G 位武器和防具清单，分别编入 `weapons.ntc` 和 `armor.ntc`。打包后单独运行成品测试。[武器测试](tests/flow/starter.rs)覆盖 1,588 个直接生产入口、2,914 步同线派生和 790 条分支，核对装备编号、预览、扣费及 19 件贝鲁纳赠装。[防具测试](tests/flow/armor.rs)绑定四份 NTC，逐件验证 2,536 次生产、13,706 步强化和改名后的混穿与换武器。

```sh
cargo test --offline --manifest-path crates/equipment-newtype-core/Cargo.toml --test flow -- --ignored
```

| 编号 | 场景 |
| --- | --- |
| NT01、NT02 | 两把同款武器、多套组合、五部位混搭、α 与 β 独立强化和镶嵌、跨武器切换、取消、模型失败、空部位、读档及非法外观 |
| NT03 | 用测试清单在工房生产火龙大剑、铠裂腿甲和 10 种珠子。按每页 7 项可验证两页数据。大剑 1、2、3 号孔为 4、2、1 级，腿甲 1 号孔为 3 级。验证每种珠子的实际技能、匠与七色锋利度客制共存 |
| NT04、NT05 | 在用和备用武器的珠子隔离、缺珠组合预览与补齐、批量出售、售完、钱包变化、入账失败、金额溢出和重复提交 |
| NT06、NT07 | 拔刀术【属性】移除、改由护石提供、多来源合并与封顶、计时边界、重绑与收刀重置。试珠说明更新，火龙两件和铠裂三件失效时清除奖励 |

NT03 的工房珠子配方为 `make_<ID>`。一级为 `attack`、`eye`，二级为 `guard`、`tenderizer`、`draw_element`，三级为 `handicraft`，四级为 `attack_2`、`eye_2`、`guard_2`、`handicraft_2`。生产上述两件装备和每种珠子各一颗共需 2,050 z 和 25 个铁矿石。
