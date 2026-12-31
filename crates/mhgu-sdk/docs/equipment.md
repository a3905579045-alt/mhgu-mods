# MHGU SDK · 装备与道具

[返回 SDK 首页](../README.md)

## 自定义素材与道具注册

[item](../src/item.rs) 模块通过版本化服务 `mhgu::ItemRegistry`（`ITM1`）与启动队列 `mhgu::ItemRegistry::Startup`（`IMS1`，经 `item::when_ready` 订阅初始化）为内容插件提供只追加的自定义素材与道具注册。GU 原版 `rItemData` 占用 `0..=2990`（`NATIVE_ITEM_COUNT = 2991`），扩展道具须显式指定稳定 ID **`2991..=65534`**（严格拒绝覆盖或修改原版道具行与文本），`max_carry` 为 `1..=99`。

`ItemRowData::material(id, rarity, sell_price, icon_type, icon_color)` 构造的素材默认不出现在战斗道具栏（`show_window = false`），搭配九语言 `ItemText` 通过 `ItemRegistry::register(&ItemDefinition)` 登记。使用 JSON 时见[物品登记与配方](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#物品登记与配方)。

注册后，工房配方和道具商店可直接引用该 ID。运行时按角色保存道具箱和随身袋内的扩展道具，内容插件无需另行读写存档。缺少定义的已存道具显示为[占位](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#道具箱存档和分页)，指定 ID 的配方仍可扣除现有数量。`is_registered` 对占位返回 `false`，后续可以正常登记该 ID。没有注册内容和对应库存时沿用 GU 原有道具表。

## 武器类型与装备注册

在游戏线程通过 Rust 注册，或使用[运行时装备清单](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#扩展装备与约定目录扫描)。两条路径都要求显式、稳定且未占用的 `id`。仅追加新行。现有装备、GMD、PWL、模型与派生槽位均受保护。

| 目标 | Rust 模块与服务 | SDK 接受的范围 |
| --- | --- | --- |
| 原生武器的新装备 | [weapon::native](../src/weapon/native.rs) · `mhgu::NativeWeaponRegistry` / `NWP1` | `w00`–`w14`，跳过 `w05`。用 `is_valid_equipment_id` 校验。原生追加行从 `native_weapon_count(kind)` 到 255，256–65535 为全局 ID |
| 独立类型与装备 | [weapon::registry](../src/weapon/registry.rs) | `WeaponId::FIRST_CUSTOM` 为 16，`EquipmentId::FIRST_CUSTOM` 为 256。构造和注册时都检查保留范围 |
| 防具 | [armor](../src/armor.rs) · `mhgu::ArmorRegistry` / `ARM1` | 系列 1287–65535。支持等级、生产、强化、商店、语言文本及男女模型与物理链 |
| 护石 | [amulet](../src/amulet.rs) · `mhgu::AmuletRegistry` / `AML1` | 等级 11–255。可追加技能池、孔数池与 GMD |

防具配置顺序是头、胸、手、腰、脚，模型槽顺序是 `body/arm/wst/leg/helm`。用 `ArmorPart::model_slot` 和 `from_model_slot` 双向转换。内置模型范围及成长行的处理见[目录校验](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#清单字段与模型)。

`NWP1` 的 `NativeWeaponLevel` 和清单共用[弓与弩的专用字段](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#弓与弩的专用字段)。`special_shots` 填速射或蹲射表的行号。`unique_shell` 用 74 表示空槽，保留旧调用者将一整槽置零的写法。超出原生行范围的弹种、速射、蹲射或蓄力箭注册返回 2。

### 高编号原生武器

`NativeWeaponBase.index` 大于 255 时，运行时以原生 `WeaponKind` 登记全局定义。与独立武器共享 `EquipmentId`，同一编号只能登记一次。原生表仍只接受 `is_valid_extended_index`，内置行、等级关联与原有派生槽保持原样。注册高编号原生派生前先登记同类母装备和目标，提供固定素材的 Lv.1 配方。高编号首造的 `NativeWeaponCreate.keys` 支持 `0` 和 `2`，后者要求曾取得对应素材。详见[工房规则](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#商店与工房)。

按[编号约定](../../../docs/content-ids.md)在插件清单中记录装备 ID。`NWP1`、`WPN9`、`WTR3` 的二进制布局保持原样。

### 装备管理服务

在游戏线程用 `equipment::when_ready(register)` 登记初始化回调。此时可以注册模板，装备清单可能还未扫描。清单中的绑定直接填写 `effects` 或 `traits`。运行时从[装备管理器](../src/equipment/service.rs)按槽位、记录或已注册的武器编号查询。

```rust
use mhgu_sdk::{equipment::{EquipmentManager, EquipmentTarget}, weapon::EquipmentId};

fn target_for(id: EquipmentId) -> Option<EquipmentTarget> {
    EquipmentManager::current()?.weapons().target(id)
}
```

| 需求 | 调用 |
| --- | --- |
| 查询全局武器 | `manager.weapons().definition(id)` 返回 `WeaponEquipment<EquippedWeapon>`，`weapon.get()` 为清单类别。`level(id, upgrade)` 接受从 0 起的强化值，`model(id)` 返回资源路径 |
| 管理武器实例 | `manager.weapons()` 提供 `grant(id)`、`upgrade(instance_id)`、`instance(instance_id)`、`equipped_instance()` 和本地武器类型 `equipped()` |
| 读取猎人装备 | `unsafe { manager.equipped(actor, slot) }` 读取穿戴，`unsafe { manager.displayed(actor, slot) }` 读取展示和幻化。只传存活的猎人地址 |
| 读取 GU 行 | `unsafe { manager.record(record) }` 从存活的 44 字节记录读取类别和实际装备。不同类别可复用 0–255 行号 |
| 登记类型专属数据 | `manager.weapons().native()` 登记 GU 武器行和派生，`manager.armor()` 登记防具系列，`manager.amulets()` 登记护石品级、技能池和孔数权重 |
| 绑定或查找 | `manager.weapons().target(id)` 解析全局武器。`manager.effects()`、`manager.traits()` 共用 `attach_json`、`register_preset_json`、`resolve_for_target` 和 `resolve_for_actor`，模板 ID 和预设名各自独立 |

`EquipmentSlot` 包含 `Weapon`、`Armor(ArmorPart)` 和 `Amulet`。遍历 `EquipmentSlot::ALL` 可读七个槽位。返回的 `EquipmentView` 分别提供武器类别与编号、防具部位与系列、护石品级。武器和防具的 `level` 从 1 起，`target()` 可用于新增装备的模板绑定。现有模板仅支持武器和防具，护石返回 `None`。

自动模型尚未分配时可以提交绑定，回调在模型就绪后收到实际编号。`mhgu:` 仅供内建模板使用。[示例](../../../plugins/mhgu-sdk-runtime/examples/plugins/custom_effect_and_trait.rs)演示了一次初始化同时注册两类模板。

`mhgu::EquipmentManagerV1`（`EQM1`）兼容既有 `NWP1`、`ARM1`、`AML1`、`EEF1`、`ETR1` 和 `WPN9` 插件。旧的 `equipment_effect`、`equipment_trait` 模块、独立的装备初始化与查询入口、分类型武器目标构造函数已标记弃用。迁移时用 `equipment::effects`、`equipment::traits` 和 `equipment::when_ready`，共享参数类型从 `equipment` 导入。旧 `WeaponRegistry::equipment(id)` 只返回独立武器数据，改用 `manager.weapons().definition(id)`。新插件需搭配提供 `EQM1` 的运行时。

### 已登记的模型资源

在游戏线程用 `EquipmentManager::models()` 取得[只读目录](../src/equipment/service.rs)。它统一列出 `EPR2` 私有模型和 Classic 已登记的武器、防具模型。查询不要求当前存在投影或已穿戴该装备。运行时并行发布 `EQM2` 和原布局的 `EQM1`，只有 `EQM1` 的旧运行时返回 `None`。

```rust
use mhgu_sdk::equipment::{EquipmentManager, ModelInfo, ModelKey};

fn private_model(handle: u16) -> Option<ModelInfo> {
    EquipmentManager::current()?.models()?.get(ModelKey::Private(handle))
}

fn count_primary_mesh_overrides() -> usize {
    let Some(models) = EquipmentManager::current().and_then(EquipmentManager::models) else {
        return 0;
    };
    models.iter().filter(|info| info.model.as_c_str().is_some()).count()
}
```

| [查询键](../src/equipment/models.rs) | 对应登记 |
| --- | --- |
| `Private(handle)` | `register_model` 返回的进程内句柄，不写入存档或网络包 |
| `NativeWeapon(kind, id)` | Classic 原生武器，传 `WeaponKind` 和类别内行号或完整的全局装备编号 |
| `Independent(id)` | Classic 独立武器，传全局 `EquipmentId` |
| `Armor(part, series)` | Classic 防具，传已启用的 `ArmorPart` 和系列号 |

`keys()` 只复制调用时已登记的键，`iter()` 按这批键逐件读取最新信息。清单扫描或私有模型登记完成后重新枚举即可看到新增项。相同路径的不同绑定可以分别查询，同号的私有和 Classic 武器也各有自己的键。目录不扫描 GU 原版资源文件。

`get(key)` 返回独立的 `ModelInfo` 副本，未知键返回 `None`。路径字段用 `as_c_str()` 读取，未覆盖的字段为空。私有防具共用归档，未指定女性网格时两性共用主网格和物理链。`model_id()` 在 Classic 自动编号分配前返回 `None`，分配后重新查询可得实际编号。私有资源和独立武器不分配 GU 模型号。

### 独立武器与装备实例

在 `weapon::registry::when_ready` 的初始化回调中调用 `register(&WEAPON, &STYLE, weapon_name, style_name, description)`。风格的 `weapon` 填类型的 `style_key()`。同一类型共用风格，每件装备有自己的名称、模型和等级。购买和生产类别显示 `weapon_name` 与 `Weapon.icon`。[`hunter::uses_primary_model`](../src/hunter.rs) 可按已绑定的主手模型选择反馈，也适用于队友。

自定义图标通过 `register_icon(slot, texture)` 把 128–255 的全局槽位绑定到一张独立的 64×64 GU TEX。路径相对于 `nativeNX`，使用 GU 反斜杠且省略 `.tex`。同一类型的装备均继承 `Weapon.icon`，运行时按各自的稀有度应用 GU 颜色。原生图集槽位仍可直接使用。

`register_equipment(&EQUIPMENT, LEVELS, name, description, model)` 接收常驻数据。`WeaponEquipment` 对应 GU 基础表中的稀有度、基准价值字段（`price`、`price_change_level`、`limit_level`）、两路属性或异常类型、固有技能号、音效请求号和打击音色。`EquipmentModel` 指定 ARC 和 MOD 的无扩展名资源路径。每个 `EquipmentLevel` 对应一个强化等级，依次声明攻击、防御、会心、属性值、孔数、斩味表编号和斩味等级。第 0 行为游戏里的 Lv.1，最后一行决定强化上限。

GU 原生固有技能由 `mSpecialSkill` 选择。属性、异常和固有技能可以由游戏的命中与装备逻辑消费。音效请求号、音色目前可通过装备定义查询。自定义招式的刀光、粒子和时间点由风格的动作事件提供。

角色 JSON 以实例号关联装备 ID、强化等级、装饰品、格位和组合。类型与风格注册见[磁斩锤入口](../../../plugins/magnet-spike/src/lib.rs)，装备条目清单见[扩展武器示例](../../../plugins/mhgu-sdk-runtime/examples/equipment/weapon/extended_weapon.json)。

### 独立武器实例定制与面板扩展（`weapon::customization`）

[customization](../src/weapon/customization.rs) 模块发布可选服务 `mhgu::WeaponCustomizationV2`（`WCM2`），在不破坏既有 `WPN9`/`EQM1` ABI 的前提下，为独立自定义武器提供四项通用扩展能力：

- **逐实例 8 字节自定义参数**：通过 `params_for_actor(actor)` 读取活体猎人当前装备的自定义参数，或通过 `params_for_instance(instance_id)` 读取角色装备箱中指定实例（`0` 表示当前穿戴）的参数。全零视为未设置（保持 V2 存档），非零值随角色存档 V3 持久化，并在联机房间装备包中携带 `WCM2` 校验载荷同步给队友。
- **逐实例有效数值解析**：通过 `CustomizationProvider::resolve_stats` 接收预填好当前等级基础值的 `EffectiveWeaponStats`，可按实例参数调整攻击、会心、防御、属性/异常类型与数值、孔数（`0..=3`）、斩味表行/等级（`0..=12`）或自定义七段斩味曲线。运行时对返回值进行范围校验与钳位，供战斗结算、详情/对比面板、孔位镶嵌与联机同步统一消费；未设置回调时直接回退静态等级表。
- **武器详情面板行**：通过 `CustomizationProvider::panel` 填充 `PanelInfo`，复用 GU 原生近战详情页（第 1 页组 2 的 39/40 瓶/炮击类型槽、50/51/52 炮击等级槽，以及第 5 页说明后缀）展示该武器类型的专有信息，并在对比面板中对变更项高亮染色。
- **工房「装备强化」定制行**：通过 `CustomizationProvider::list_options` 返回最多 `MAX_OPTIONS`（32）项 `CustomizationOption`（标签、费用、最多 4 种材料、目标参数和当前生效标记），在工房强化界面分页展示、实时预览并按实例提交。若切换后孔数减少导致已镶嵌装饰珠超槽，预览会隐藏超槽珠子，确认前检查道具箱空位并在成功后自动退回道具箱。未绑定提供者的武器保持原有默认路径。

在 `list_options` 返回的首项及后续各组的开头插入 `CustomizationOption::section(c"分组名")`，即可在「装备强化」选中武器后先列出「强化武器」和最多三个自定义分组。标题计入 32 项上限，不参与预览或交易。空组置灰，组内每页 8 项。标题使用超出合法价格范围的保留记录，旧版 WCM2 运行时会过滤标题并保留普通选项。未声明分组时仍按单列表展示。

### 商店、生产与派生

在同一次初始化回调中，给已注册的装备登记商店上架与纯材料配方。四类登记相互独立，每把武器可登记一条商店上架项（`trade::register_shop` 或带 GU 解锁标志的 `trade::register_shop_with_flags(id, open_flag, open_flag2)`）、一条制造配方、每个起始等级一条强化配方，以及最多 `trade::MAX_DERIVATIONS`（7）条正向派生配方。

商店购买价（`3 * price`）、工房制造费（`price + price / 2`）、各等级强化费（GU `calcLevelPrice(next_upgrade)`）、派生费（`target.price`）及出售基础价（`calcLevelPrice(cur_upgrade)`，再叠加已镶嵌装饰珠卖价）均按 GU 原生公式由 `WeaponEquipment` 的基准价值字段自动推导；SDK 亦提供 `trade::{level_price, shop_price, forge_price, upgrade_price, derivation_price, base_sale_price}` 供查询。

商店购买与工房制造会生成一个未强化实例。强化配方的起始等级与派生的最低要求等级 `min_upgrade` 均从 0 计，对应游戏显示的 Lv.1。

派生既可以从父武器通过 `trade::register_derivation` 正向登记，也可从子武器通过 `trade::register_derived_from` 反向声明。工房「装备强化」与「装备管理」共用格位和整理顺序。选中独立扩展武器后，按实例显示当前等级的升级配方与全部派生分支（包括尚未达到等级门槛的锁定预览）。确认派生后将当前实例替换为目标装备的指定等级（默认 Lv.1）并返还超槽装饰珠。新增原版武器之间的派生可通过 `weapon::native::NativeWeaponRegistry::register_derivation` 或 JSON 的 `derivations` / `derived_from` 登记（不可修改原版已有武器行）。

```rust
use mhgu_sdk::weapon::trade::{self, Material, Recipe};

trade::register_shop(EQUIPMENT.id)?;
// 或按 GU 原生村/集会所进度条件上架：
// trade::register_shop_with_flags(EQUIPMENT.id, 2, 0)?;

trade::register_recipe(EQUIPMENT.id, Recipe {
    materials: [
        Material { item: 100, quantity: 3 },
        Material::EMPTY,
        Material::EMPTY,
        Material::EMPTY,
    ],
})?;
trade::register_upgrade(EQUIPMENT.id, 0, Recipe {
    materials: [
        Material { item: 101, quantity: 2 },
        Material::EMPTY,
        Material::EMPTY,
        Material::EMPTY,
    ],
})?;
trade::register_derivation(EQUIPMENT.id, 2, TARGET_EQUIPMENT.id, Recipe {
    materials: [
        Material { item: 102, quantity: 1 },
        Material::EMPTY,
        Material::EMPTY,
        Material::EMPTY,
    ],
})?;
// 或从子装备侧反向声明来源父武器：
trade::register_derived_from(TARGET_EQUIPMENT.id, EQUIPMENT.id, 2, Recipe {
    materials: [
        Material { item: 102, quantity: 1 },
        Material::EMPTY,
        Material::EMPTY,
        Material::EMPTY,
    ],
})?;
```

SDK 实例的工房列表预留一行同名强化，另有七个派生目标。原生旧行保持五个派生槽。独立武器清单还可用 [`derived_from.steps`](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#同一派生的分段配方) 和 [`upgrade_points`](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#商店与工房)，Rust 服务签名不变。

材料填写 GU 道具编号，每项数量为 1–255，同一配方内编号不重复。`WeaponEquipment::price` 范围为 0–9,999,999z（超出上限、`price_change_level == 1` 或 `limit_level >= levels.len()` 均会被拒绝）。运行时在确认页用游戏的道具表检查编号，同时检查角色的余额、持有量和装备箱容量。

## 装备特效、预设与内建模板（`equipment::effects`）

[特效模板](../src/equipment/effects.rs)通过 `manager.effects()` 登记，使用新增武器或防具部位的显示模型。防具可跟随幻化。

- 插件用 `EffectTemplate::new(name, schema, instantiate)` 声明常驻描述符，调用 `manager.effects().register_template(&TEMPLATE)` 登记。`ParamField` 支持布尔、整数、浮点、字符串、资源路径、三种数组和原始 JSON。管理器解析预设、范围和默认值后传入只读的 `ParamView`。模板需要保留的字符串或数组须在回调返回前复制。
- **生命周期与自定义武器状态**：模板按需实现回调 `on_preload`、`on_attach`、`on_part_update`（接收 `PartUpdateContext`，含 `native_states` 位标、`motion_id`、`delta_frames` 与 `custom_states`）、`on_detach`、`on_particle_release` 及 `resolve_arc`。扩展武器插件可通过 `bind_state_provider(weapon_id, StateProviderFn)` 提交自定义武器状态掩码，并在动作或音效回调中用 `resolve_for_actor` / `resolve_for_target` 查询当前绑定的模板实例句柄。
- **共用原生部件原语（`part_fx`）**：内置模板与第三方插件共用 `equipment::effects::part_fx`，覆盖绘制组开关（`set_draw_group` / `get_draw_group`）、MRL 材质动画与跳转末尾（`play_material_anim`）、部件 LMT 运动层管理（`ensure_motion_layers`、`bind_lmt_bank`、`play_motion_layer`、`stop_motion_layer`）、原生/外部 SRQR 音效挂载与触发（`bind_native_sound_request`、`play_native_weapon_se`、`play_srqr_cue`）以及 PEL 显式选择器粒子发射（`emit_pel_selectors`）。运行时亦可通过 `attach_json` 与 `register_preset_json` 动态追加预设与绑定。

## 装备战斗与数值词条（`equipment::traits`）

[战斗词条](../src/equipment/traits.rs)通过 `manager.traits()` 登记，使用实际穿戴的装备和数值。

- 防具使用实际系列 `record + 6`。同系列多件匹配时，系列级词条只执行一次。
- 构造常驻 `TraitTemplate::new(name, schema, instantiate)`，与特效共用 `equipment` 模块中的参数和目标类型。
- **事件回调**。按需实现 `on_evade`（`TraitEvadeContext`）、`on_art_gauge`（`TraitArtGaugeContext`，来源为 `Hit`、`Other`、`Alchemy`）、`on_crit_roll`（`TraitCritContext`）、`on_stats`（`TraitStatsContext`）、`query_chaotic_affinity` 与 `query_named`。
- 在游戏线程用 `manager.traits()` 注册和查询。`equipment::traits::combat_fx` 提供原生斩味恢复、回避装填、狩技槽增加、技能查询与音效反馈。

### 弩炮特殊射击表

游戏线程可用 [`weapon::native::SpecialShot`](../src/weapon/native.rs) 的 `rapid(row)` 和 `siege(row)` 查询 GU 速射、蹲射表，取得弹种编号与连发数或蹲射装填数。行号 0、数据未就绪或行越界返回 `None`。GU 的 `0x13F298` 和 `0x13F2A0` 分别从 `0x1856B18` 单例的 +256、+264 取表，表 +100 为行数，+108 指向 8 字节记录，记录 +4、+5 为弹种和数量。此查询只读，无需注册内容。

### 狩猎笛与猎虫

游戏线程通过 [`weapon::native`](../src/weapon/native.rs) 读取 GU 1.4 当前加载的表。接口仅返回复制出的值，无需注册。表未就绪、索引越界或调用线程不符时，单项查询返回 `None`，旋律列表可为空。名称按当前语言通过 `0xB84114` 查询。

- 狩猎笛（装备类别 19）的等级行 +18 为 `song`。`horn_notes(song)` 从 `0x1856B18` 单例 +452 的 `fueMusicData` 读取 8 字节记录 +4 至 +6，原版 0–49 行均有效。
- `HornMelody::for_song(song)` 按 `0x13F2C0` 的规则扫描 +460 的 `fueMusicScData` 前 75 行。12 字节记录 +4 至 +7 的每个非零音必须属于该笛，+8 为效果行号。原生判定 `0x11C93F0` 将最新输入与 +4 比较，因此返回的 `notes` 已按吹奏顺序反转，忽略零位即可。保留原谱号顺序及同效果的不同谱。
- `HornMelody::name()` 沿用 `0x581308` 的查法。从单例 +456 的 `fueMusicInfData` 取 16 字节记录 +4 的消息号，乘三后取 `0x1856B60` 的每组三条文本中的标题。
- 操虫棍（装备类别 20）的 `kinsect_name(id)` 可查当前虫种及初始种。与 `0x5838E0` 一致，按单例 +268 的 `insectData` 取 56 字节记录 +52 的消息号，查询 `0x1856B64`。文件中该字段在行首，由 `0xED7D8` 展开。

## 可选装备会话

[equipment_session](../src/equipment_session.rs) 通过 `mhgu::EquipmentSessionV3`（`EQS3`）向一个常驻提供方开放本机猎人的装备管理页、独立角色文件、共用扣料和私有装备副本。通过 `scene::when_ready` 在游戏线程调用 `register`，传入 `Listener`、文件名前缀和扩展名。服务复制描述符，回调和接收缓冲区只在调用期间借用。无提供方、未选定角色或未匹配对象时保留 GU 原有流程。

| 调用或事件 | 约定 |
| --- | --- |
| `register_online` | 为同一提供方启用联机私有配装和一份可选详情。传入 `Listener`、`Profile`、前缀和扩展名。按注册结构的 `size` 读取附加描述符，`EquipmentSessionV3` 函数表和普通 `register` 不变 |
| `register_online_with_preview` | 在 `register_online` 的参数后传入 `Some(TitlePreview)`，可为选人界面提供显示配装。SDK 仅在注册结构足够大时读取此字段。传入 `None`、旧版注册或旧版运行时均保留原预览 |
| `register_online_with_preload` | 在预览回调之后追加可选的 `LoadReady`。片头影片退出后，运行时在游戏线程通知提供方开始准备。读取角色列表或创建角色前逐帧询问，首次询问也能触发准备。准备中返回 `false`，成功或失败后都应返回 `true`。不得在回调内等待后台任务。旧运行时忽略新增字段，提供方仍须处理提前到达的 `LOAD` |
| `register_online_with_support` | 追加可选的 `BattleSupportFn`，出发时一次解析队友的 `Support` 和跳跃攻击、击晕、部位破坏百分比。旧运行时沿用 `Profile.support`，旧提供方的新增百分比均为零 |
| `register_online_with_options` | 用 `OnlineOptions` 一次选用上述预览、预加载、出发支援以及本机的 `reactions` 回调。运行时按注册结构大小逐项读取，旧提供方的出发支援仍然可用。旧运行时忽略末尾的 `reactions`，需要动态抗性时须配套更新 |
| `TitlePreview` | 首次 `LOAD` 前就可能收到。游戏线程传入槽号、公会卡身份、正式文件长度、上下文、`ReadRange` 和输出指针。按偏移读取指定字节数，短读或超界返回 `false`。上下文和指针只在回调内有效。验证该槽后写入 `Loadout` 并返回 `true`，失败返回 `false`。只用显示字段，宿主按预览槽的性别检查模型。不要激活配装或借用当前角色会话 |
| `armor::fits_hunter(kind, row)` | 在游戏线程查询本地猎人的防具模型是否存在并适合角色性别。只检查防具部位和模型，不检查武器类型。表未就绪时返回 `None` |
| `Profile::snapshot` | 当 `LOAD` 或菜单回调更新过投影，回调返回后才采集最终生效的公开字节。同步调用一次 `Sink`，没有详情可不调用。四字节 `tag`、编码和版本由提供方决定，宿主管理长度与发送预算 |
| `Profile::inspect` | 宿主传入 [`PeerEquipment`](../src/equipment_session.rs)、按键和提供方只读字节。前者包含槽位、猎人名、武器类别、风格编号、狩技槽和 SP 位。原生字段与提供方字节可独立变化，指针只在调用期间有效。返回 `true` 显示自绘页，返回 `false` 沿用 GU。关闭时传空指针。查看不要求本机已有投影 |
| `Listener::character` | `LOAD` 给出角色槽和八字节身份。身份为零时停用会话。GU 保存成功后、SDK 提交前才发送 `SNAPSHOT`。此时可调用 `stage`，再用 `read_file` 读取 `TEMP` 校验。收到 `COMMITTED` 后调用 `finish(slot, true)`。GU 保存失败只发送 `ABORTED`，SDK 写入失败则发送 `INTERRUPTED`，保留待恢复数据。文件格式、版本、重试和冲突处理由提供方决定 |
| `Listener::menu` | `ENTRY` 查询原版装备管理菜单的追加项，返回 `DISPLAY` 和一行非空文字启用，返回 `PASS` 保留六项。`OPEN` 和 `ROOT` 进入页面，`INPUT` 收到 GU 按键与场景标志，`CLOSED` 释放临时状态。子页面返回 `DISPLAY` 时提交至多六行 UTF-8 文本和选中行，宿主同步光标、高亮和行首标记。`PASS` 交回 GU，`DISMISS` 关闭页面并消费当前按键 |
| 道具箱快捷入口 | 调用 `enable_menus()` 且本机猎人已绑定私有配装时，从装备组合或风格与狩技进入的首个 `ROOT` 分别附带 `EQUIPMENT_SETS` 或 `STYLE_AND_ARTS` 标志。后续 `INPUT` 不携带这两个标志。忽略标志时仍可进入装备管理首页 |
| `enable_menus()` | 已注册的提供方按需启用 `mhgu::EquipmentMenuV3`（`EQM3`）。个人状态、铁匠工房、装备店分别发送 `STATUS`、`SMITHY`、`SHOP`。开始菜单的「装备详情」也发送 `STATUS`，本次打开和后续 `INPUT` 的 flags 含 `EQUIPMENT_DETAILS`，可据此默认选中武器。首次事件不携带进入时的确认键。返回 `OVERLAY` 后由提供方绘制，逐帧收到 `INPUT`，返回 `PASS` 时原生控制器继续处理。鼠标等非手柄输入退出最外层时可返回 `BACK`，由宿主在本次更新中执行一次返回。两个 `STATUS` 入口在原版窗口初始化前请求接管，接管后退出时只调用取消音效和关闭流程。退出和强制关闭释放临时状态 |
| `equipment_icon(part, registered, rarity)` | 在游戏线程按装备本体查询。原版部件和扩展武器分别传入各自的类型与行号。返回图标槽、相对 `nativeNX` 的 TEX 路径、像素裁剪框、1–11 级稀有度及 ARGB 颜色。省略稀有度时沿用原表或注册值。第 0 行查询部位或武器类型图标。原版与扩展类型均默认使用第 1 档颜色。未注册的扩展类型或无效参数返回 `None` |
| `registered_weapon_name(kind)` | 在游戏线程读取武器插件登记的类型名称，返回独立字符串。没有对应注册时返回 `None`。扩展类型号与 GU 装备种类号分开解释 |
| `preview`、`sharpness` | 装备箱、工房和商店可传递候选部件供 GU 原生试穿模型使用。个人状态和装备详情不创建试穿场景。传入 `None` 恢复当前外观。可按原生表行读取锋利度曲线。试穿不调用 `project` |
| `vitals`、`status_values` | 在游戏线程读取体力、耐力上限和本机猎人当前私有副本的 GU 结算结果。攻击、会心、防御、双属性与五耐性均为有符号值。没有有效副本时 `status_values` 返回 `None`。村庄或集会所可以用 `native_status` 单独读取原穿戴的武器名及状态，无需解除私有副本。耐性依次为火、水、雷、冰、龙，武器属性编号仍按 GU 编码 |
| `balance`、`stock`、`credit` | 查询钱包与素材，预检或实际发放一笔款项。超过钱包上限时拒绝整笔入账 |
| `progress`、`cost` | 查询角色进度，按 GU 钱包和至多四种普通素材分别预检或扣除。不允许以原生装饰品充当共用素材 |
| `art_limit`、`hunter_arts`、`allows_art` | 按 GU 风格取得狩技栏和 SP 上限，按原生装备类别查询当前猎人已解锁且可用的狩技。类别 0 只查询通用狩技 |
| `extra_styles(kind)`、`registered_style(kind)` | [配装服务](#私有配装参数)分别按 GU 装备类别列出追加风格、按扩展武器类型查询随武器登记的风格。两类编号可重叠。返回风格编号、名称、说明、狩技槽和 SP 上限。未注册时分别返回空列表或 `None` |
| `project_with(loadout, extra_style, modifiers)` | 原版武器的追加风格通过 `u16` 单独提交，`Loadout.style` 保持公会索引 0。扩展武器按类型绑定风格，`extra_style` 和 `Loadout.style` 均传 0 |
| `art_name(id)` | 从 GU 消息表读取狩技名，不检查本机解锁进度。缺少文本时显示编号 |
| `art_description(id)` | 从同一可选服务复制 GU 狩技的本地化简短说明。无服务或无法读取时返回 `None` |
| `project`、`projected` | 提交已计算的 `Loadout` 或传入 `None` 恢复原装备。检查模型表行、风格、狩技和弹种，匹配时仅改猎人的私有副本。固定斗技配装、猎猫及其他猎人不应用个人副本。联机使用须通过 `register_online` 启用 |
| `registered(kind, id, upgrade)` | 通过注册器核对具有可用模型的独立近战武器，返回此风格的狩技栏位数。强化从 0 开始，缺定义或类型不匹配返回 `None` |
| `parameter(actor, tag)` | 只读取当前猎人所绑定的私有装备参数。键是四字节，值是有符号 32 位整数。其他猎人、普通装备、未提交参数时返回 `None`。参数的含义由提交者和使用方约定 |
| `Listener::battle` | 仅派发已订阅的事件。拔收刀时设置 `BattleReply.update_stats` 才提交返回的绝对属性值。成功格挡及近战命中后可请求一次锋利度回复。内容方负责条件、数值和资源清理 |

`Loadout.parts` 保存七个实际部位，`appearances` 只存同类外观 ID，零表示沿用本体。武器的 `WeaponData.level` 是独立的 [NativeWeaponLevel](../src/weapon/native.rs)。传入枪管改造前的武器攻击，配装总攻击已经计入枪管。可选 `sharpness` 填七色累计终点，末项 450，全零使用等级行的 `kire_type`。改造旗标、猎虫、二名与特殊能力也由实际武器提交。

私有独立武器用 `WeaponData.upgrade` 标识零基阶段，引用 Classic 时对应注册表的源行。提供方使用 [`customization::PROJECTION_KEYS`](../src/weapon/customization.rs) 按 `CustomParams` 下标取键（`WCP0` 至 `WCP7`），在 `parameters` 中填写对应字节的值，范围为 0–255。仅影响该投影、任务副本和现有 WCM2 联机资料。`params_for_instance` 仍读取装备箱实例。其他键继续使用 `parameter` 本机查询。

[`Hunter::weapon_attack()`](../src/hunter.rs) 从当前 `cEquip + 24` 的武器记录调用 GU `0xDB7E0`，返回武器自身的攻击力。需要计入猎人增益时用 `Hunter::attack_power()`。

`Loadout.skills` 对应 GU 装备表的 20 个原生技能编号位，0 表示空位。提供方自行结算的属性和通过 `Modifiers` 提交的参数不占这些位置。

`Loadout.events` 可按需启用以下能力。

- `TICK` 允许提供方在入场、拔收刀或计时回调中用 `BattleReply.ticking` 请求下一次更新。计时回调的 `elapsed` 为当前猎人本次经过的 GU 时间单位，每秒 60 单位，允许小数。返回 `false` 的 `ticking` 停止后续更新。
- `ELEMENT_DAMAGE` 允许提供方在入场、拔收刀或计时回调中返回当前 `element_damage_bonus`，以额外百分比表示。0 恢复原倍率。只影响当前绑定猎人命中的正元素伤害，保留 GU 的物理与异常结算。

`EquipmentSessionV3` 扩展了 `BattleReply`，提供方和查询私有武器参数的插件须与运行时配套构建。

游戏线程可以使用 [`keyboard::edit`](../src/keyboard.rs) 打开 GU 的全键盘。传入标题、初始值和长度上限，确认时返回新文本，取消返回 `Ok(None)`。调用前释放插件状态锁。

自绘输入框可在游戏线程调用 [`keyboard::Inline::open`](../src/keyboard.rs)，用 `text()` 读取初始值及当前文本，逐帧调用 `poll()` 处理变化、确认和取消。两种键盘都接受 1–26 个 UTF-16 单元的长度上限。内联驱动忙或未初始化时返回 `Error::Unavailable`。结束或强制退出时在游戏线程释放句柄。由调用方选择键盘，SDK 不安装挂钩。

GU 1.4 的 `0x191F6F8` 指向常驻驱动。空闲时由 `0x863924` 清理上次回复，`0x863978` 将阶段从 3 改为 4。原生更新 `0x862570` 调用 `0x862D88` 打开键盘并负责每帧 Calc。变化、移光标、确认与取消分别由 `0x863A24`、`0x863AC0`、`0x863B54`、`0x863C4C` 更新事件和文本。插件不替换原生回调。提前关闭沿用 `0x862D28`。

[`item::name`](../src/item.rs) 通过当前语言的 `itemData` 消息表查询素材名称，包含已注册的扩展道具。

具体原生调用和回退见[运行时装备会话](../../../plugins/mhgu-sdk-runtime/docs/equipment.md#私有装备会话)。

### 私有模型资源

[`equipment_session`](../src/equipment_session.rs) 的两张投影表同时使用。`EquipmentProjectionV1`（`EPR1`）继续提供风格、狩技说明、战斗参数查询以及普通 `project_with`，这些入口继续使用，不标记弃用。`EquipmentProjectionV2`（`EPR2`）增加资源登记和带模型的投影、试穿。单独发布新版本保留了原 `Loadout` 的 ABI 和旧插件的调用方式。跨来源查询和枚举使用[装备管理器的模型目录](#已登记的模型资源)。

1. 在游戏线程调用 `register_model`。宿主复制 `ModelDescriptor` 的路径。GU 类别传 `id = 0`，独立类型传全局武器编号。登记结果仅供当前进程使用，缺少 V2 或无效描述返回 `None`。
2. `Outfit.view` 保存普通 `Loadout`。`models.weapon` 指独立武器本体，`models.visible` 依次为武器、头、胸、腕、腰、脚的显示资源。零句柄沿用原行。用 `project_outfit` 一次提交整套配置，仅当 `Models` 所有字段均为默认值时调用 V1。用 `preview_outfit` 试穿，`project(None)` 撤销投影。
3. `models.isolate_traits` 阻止私有装备记录参与 Classic 战斗词条匹配，包括穿戴查询、属性计算和回调。它不改变 `equipped` 和显式按目标查询 `resolve_for_target` 的结果。需要按猎人判定词条时用 `resolve_for_actor`。
4. 部件特效随可见模型。零句柄匹配 Classic 显示装备，`models.weapon_appearance` 可指定同类武器的外观行。非零句柄直接加载私有资源，跳过 Classic 的部件特效。
5. `OnlineOptions.title_outfit` 和 `peer_models` 通过大小检查按需启用。前者输出含资源的选人外观，后者仅从本地内容解析已收到的附件。不能把网络提供的路径、句柄或指针交给资源管理器。

独立近战类型用 `registered_kind`、`registered_id` 和 `upgrade` 选取实际注册武器或私有显示身份，`registered_look` 仅选同类型外观。原生承载部位为类别 7，风格字节为 0。注册风格的动作和模型仍由原提供方负责。临时配装没有 Classic 实例号，`equipped()` 返回实际类型，`equipped_instance()` 返回 `None`。菜单扩展使用独立服务表，保留 `EquipmentSessionV3` 布局。

### 私有配装参数

[`mhgu::EquipmentProjectionV1`](../src/equipment_session.rs)（`EPR1`）把风格查询和私有配装提交放在同一张服务表中。`EquipmentSessionV3` 的 `Loadout`、事件和回复布局保持不变。调用均在游戏线程进行。

风格自管的回避与防御使用可选的 [`mhgu::StyleSkillsV1`](../src/weapon/style/skills.rs)（`SSK1`）。`EPR1` 的返回记录和 `SRL4` 的规则表均有固定布局，因此把动作查询、步法登记和防御窗口观察放在一张新表中。旧运行时没有该表时，查询得到零调整，登记返回 `false`，风格仍可使用原生判定。详见[动作接口](style.md#命令运动与退出)。

- 装备提供方用 `project_with(&loadout, extra_style, &modifiers)` 一次提交部位、风格和[调整量](../src/equipment/modifiers/mod.rs)。原版风格和独立武器传 `extra_style = 0`。没有额外参数时可直接用 `project(Some(&loadout))`。用 `project(None)` 撤销。
- 使用 `register_online` 的提供方可选填 `Profile.support`。SDK 在 GU 复制出发配装时传入详情字节和队友槽位，由提供方返回 [Support](../src/equipment/modifiers/mod.rs) 中的道具共享、武器参数（含旋律）与可选的命中和观察回调。接收端按冻结资料匹配任务猎人。`observe` 只能观察本机回放的角色，角色释放时会收到重置信号。默认值保留 GU 原处理。
- 运行时复制参数。若提供[条件回调](../src/equipment/modifiers/condition.rs)，函数必须在整段绑定期间可调用。由提供方根据采样决定触发条件、数值和计时，收到重置信号时清除旧状态。用 `active_effects(actor)` 读取已生效的状态，查询本身不推进计时。
- 使用原生蓄力、槽或强化计时的武器和风格沿用 GU 的结算。自行管理这些机制时，在使用处调用 [`weapon_modifiers(actor)`](../src/equipment_session.rs)。本机读取当前任务装备，远端回放读取该猎人的出发快照。缺少服务或没有匹配的绑定时返回零调整量。
- 自行计算炮击、榴弹瓶或爆炸时，用 `ordnance_modifiers(actor)` 读取同一猎人的 [`impact::Ordnance`](../src/equipment/modifiers/impact.rs)。炮击只对物理部分应用 `shelling`，龙击炮起算冷却时调用 `wyvern_cooldown(base)`。原生调用已经结算的部分不再处理。`EPR1` 的返回结构按值传递且长度固定，炮击参数通过可选的 `mhgu::EquipmentOrdnanceV1`（`EOR1`）单独读取，不改变现有函数表。

同一版 SDK 和配装提供方须配套构建。新增字段放在私有配装参数及回调里，公开配装字节与角色文件格式由提供方管理。按照实际需求填写下列字段，未提供的回调和零调整量均保留原生行为。

| 输入 | 回调时机和结果 |
| --- | --- |
| [条件](../src/equipment/modifiers/condition.rs) | `Sample.reset` 清理旧计时，`spawned` 表示任务或力尽后的首次存活采样。临时原生技能只影响当前私有装备的技能位。`Actions` 中的回复、装填、病毒等请求只执行一次。即时事件的 `elapsed` 可为零。`STANCE_CHANGE` 在拔刀或纳刀时立即采样 `drawn`，不推进时钟。`DEFENSE_CHANGE` 让依赖防御的能力在同次重算时读到最终防御 |
| [命中](../src/equipment/modifiers/impact.rs) | `Before` 可被多次查询，不能消耗机会。`Applied` 提供已确认的武器命中，允许请求独立追加伤害。`Blast` 表示实际引爆。物理百分比、属性、异常、硬直、破坏和昏厥分别结算。额外伤害绕过武器命中和狩技积累。`threat` 调整新增仇恨，`target_weight_cut` 只降低选敌时的临时权重 |
| [防御](../src/equipment/modifiers/defense.rs)与[移动](../src/equipment/modifiers/movement.rs) | 区分直接接触、实际扣血、硬直和有效回避。移动观察携带实际耗耐、完成的回避、狩技发动或自动纳刀结束。移动速度只影响主动移动 |
| [动态抗性](../src/equipment/modifiers/defense.rs) | 登记 `OnlineOptions.reactions`，在需要的配装上启用 `condition::REACTIONS`。回调读取当前猎人和配装的条件参数，同时启用 `ENRAGED` 时收到判定当刻的同区发怒状态。可能多次查询，不推进计时或消耗资源。返回的 `Reactions` 按大小两档分别与常驻减免取较大值，100 免疫该反应。龙风压单独选用 `Normal`、`ReduceToLarge` 或 `Ignore` |
| [武器资源](../src/equipment/modifiers/weapon.rs) | 在原生扣除斩味、弹药和瓶时作一次决策。完成磨刀、手动装填或装爆破瓶才发送整备事件。回避回复与固有效果协调，普通装填仍受库存和弹仓限制 |

自管蓄力可调整目标时间，按速度推进的动作则用 `charge_rate` 调整速度。同一蓄力只选一种，释放后的挥击、硬直和输入窗口仍由动作本身控制。

```rust
let params = mhgu_sdk::equipment_session::weapon_modifiers(actor);
let threshold = params.charge_time(base_time);
let gain = params.gauge_gain_int(base_gain, &mut gauge.remainder);
let duration = params.power_duration(base_duration);
```

[`Params`](../src/equipment/modifiers/weapon.rs) 的 `gauge_gain` 只放大浮点槽的正增量。整数槽用 `gauge_gain_int`，按猎人、按槽保存百分之一点的余数，满槽或重置时清零。扣费和直接填满沿用原值。`power_duration` 只延长普通武器强化，倒计时也可用 `elapsed / params.power_duration(1.)` 推进。狩技槽、狩技时长和冷却单独结算。

`extra_shells` 增加铳枪弹仓容量，任务开始时一并装满新增容量，后续装填量由动作决定。`extra_phials` 只增加盾斧普通瓶容量，不补瓶。
