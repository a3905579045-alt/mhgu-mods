# equipment-newtype-api

[Newtype 插件](../../plugins/equipment-newtype/README.md) · [接口定义](src/lib.rs) · [预编译内容](../equipment-newtype-core/README.md)

可选内容插件在 Forge 游戏线程通过 `when_ready` 注册初始化函数。服务为 `equipment-newtype::RegistryV1`，标记为 `NTE1`。预加载时，提供方在基础内容解析完成后发布服务，在游戏线程依次执行启动队列。请在初始化回调内完成内容包、特性扩展、面板和表现模板的登记。开始合并校验后停止接受新登记。

| 接口 | 约定 |
| --- | --- |
| `build_pack` | 在宿主构建脚本启用 `compiler` 特性，将本插件的 [YAML 清单](../../plugins/equipment-newtype/weapons.md#yaml-清单)编译到 `OUT_DIR/newtype.ntc` |
| `register_embedded_pack!` | 在武器和风格注册成功后调用。通过 `when_ready` 排队，提供方就绪后登记嵌入当前 NRO 的内容。没有提供方时保留原插件功能 |
| `register_pack` | 提交一份完整 `.ntc`。服务在返回前解析并持有定义。重复注册同样的包只生效一次，冲突的新包被拒绝 |
| `register_presentation` | 传入带命名空间的 ID、表现类型、播放和停止回调。服务复制 ID，回调所属插件需要常驻。持续表现返回非零句柄，单次音效无需停止。未登记的表现不会阻止数值结算 |
| `feature::register` | 按特性 ID 一次登记一组事件回调。旧版服务不提供此能力时返回 `false` |
| `snapshot` | 返回当前个人配装的只读副本，包括会话版本、七个实例 ID 和常驻攻防会心。未就绪返回 `None`，临时停用个人配装时 `active == 0`。实例按武器、头、胸、腕、腰、脚、护石排列，空位为 0 |

ABI 使用 `repr(C)`、显式大小和调用期借用。调用方不能保留临时指针。选择插件与保存状态的原生入口由 [GU 装备会话](../mhgu-sdk/docs/equipment.md#可选装备会话)提供。

## 从武器插件登记

[穿龙棍](../../plugins/tonfa/newtype.yaml)与[磁斩锤](../../plugins/magnet-spike/newtype.yaml)的试作型只使用标准装备、配方与内建斩味。自定义参数模板见[测试清单](../../plugins/equipment-newtype/tests/fixtures/tonfa.yaml)。需要为其他插件接入 Newtype 时，在插件的 `Cargo.toml` 中添加两项依赖。编译器只在宿主构建脚本使用。

```toml
[build-dependencies]
equipment-newtype-api = { path = "../../crates/equipment-newtype-api", features = ["compiler"] }

[dependencies]
equipment-newtype-api = { path = "../../crates/equipment-newtype-api" }
```

1. 在 `build.rs` 的 Switch 构建路径调用 `equipment_newtype_api::build_pack("newtype.yaml");`。可以只写一个文件，也可以将定义分到 `newtype/` 目录的 `*.yaml` 中。沿用 Cargo 默认的包文件跟踪时，首次新增同名目录也会重建。游戏端仍只登记一份 NTC v1。
2. 在插件 `registry::when_ready` 的初始化函数中完成原有注册，成功后调用 `equipment_newtype_api::register_embedded_pack!();`。服务提前或延后加载均可。主插件没有独立武器列表。
3. 清单中用 `model.registered: true` 指定独立武器，`kind` 是注册类型，`row` 是全局装备 ID。可[直接提供模型资源](../../plugins/equipment-newtype/weapons.md#直接指定模型资源)，省略时查找同编号 Classic 装备。部件特效只跟随可见的 Classic 模型，Newtype 战斗能力通过特性声明。每个派生节点有独立的装备 ID、[基础属性 `stats`](../../docs/design/equipment-newtype.md#统一属性) 和 `group`，多个节点可共用同一模型。各包通过 [`craft` 和 `derive`](../../plugins/equipment-newtype/weapons.md#装备分组与派生配方) 声明直接生产和派生，需要自定义特性或客制时再提供模板和客制组。
4. `templates` 的键就是特性 ID。`features` 用同一个键引用模板，直接写字段，例如 `"tonfa:ex": {gain_pct: 120}`。只用默认值时写 `"tonfa:ex": {}`。模板和特性的 `version` 默认都是 1，保留该字段名用于版本匹配。按[字段类型和修改权限](../../docs/design/equipment-newtype.md#特性字段与修改权限)填写 `operations`，例如 `[Add, Override]`，省略或留空即只读。
5. 特性模板的 `registered_kind` 指定所属类型。顶层整数、布尔值和枚举字段可填 `label` 与四字节可打印 ASCII `parameter`。每把武器最多导出 8 个不同的键，值须能表示为 `i32`。布尔值转为 0 或 1，枚举按声明顺序从 0 编号。插件在创建本机武器状态时调用 `mhgu_sdk::equipment_session::parameter(actor, *b"TFEX")` 等查询。未绑定时返回 `None`，插件自行使用原值。参数单位、默认值和动作规则均由武器插件定义。

独立武器可以通过 SDK 的 [`PROJECTION_KEYS`](../mhgu-sdk/src/weapon/customization.rs) 按字节下标取得四字节键 `WCP0` 至 `WCP7`，参数值须在 0–255 内。SDK 把它们写入对应的临时客制字节，供战斗和联机读取。其他键仍只用于本机投影。

插件的动作和视图可以直接读取特性参数。参数还会改变面板时，可在构建脚本中为[特性定义](../equipment-newtype-core/src/feature.rs)编译相应的属性修改。[褪色者](../../plugins/tarnished/docs/implementation.md#newtype-v1)按节点生成质变效果，战灰只选择动作。两者共用[按实例客制](../../plugins/equipment-newtype/weapons.md#按实例客制)的流程。

使用 1% 至 500% 且缺省为 100% 的倍率时，可用 `Percent::new(*b"TFEX", "EX")` 在武器插件中声明一次键与名称。`for_actor(actor)` 只读该猎人正在使用的参数。面板的 `Region::percent_pair(left, right)` 只读当前预览，两项都存在才绘制。武器插件自行决定取值时机、取整、消耗和回复规则。其他单位或范围继续用原始参数查询。

## 特性事件与装备操作

[特性扩展](src/feature.rs)复用 `RegistryV1`，旧客户端可以继续登记内容包和绘图回调。内容插件在 `register_embedded_pack!` 的成功回调中按特性 ID 登记操作。每个特性可登记一个生产回调和多个操作。操作 ID 在特性内唯一且非零，重复登记会拒绝整批。

[`Model`](src/feature.rs) 是打开动作时的只读装备快照。`model.id` 标识实例，`model.get(key)` 读取属性。插件实现 [`ui::Action`](src/feature/ui.rs)，在 `view` 中组合控件，在 `update` 中处理本地消息并返回 `Effect`。消息和 Rust 字符串的所有权留在插件内。

```rust
use alloc::string::String;
use equipment_newtype_api::feature::{self, Model, ui::{self, Action, Effect, Ui}};

struct Rename(String);

impl Action for Rename {
    type Msg = Self;
    const VALUE: &'static str = "name";

    fn view(model: &Model<'_>, ui: &mut Ui<Self>) {
        ui.text_input("武器赐名", model.get(Self::VALUE).unwrap_or_default())
            .max_length(12)
            .on_submit(Rename);
    }

    fn update(model: &Model<'_>, Rename(text): Self) -> Effect {
        let name = text.trim();
        let value = (Some(name) != model.get("base.name")).then(|| name.into());
        Effect::SetString(Self::VALUE, value)
    }
}

pub fn register() -> bool {
    feature::register(c"demo:label", &[ui::augment::<Rename>(1, c"赐名")])
}
```

- `ui::augment` 把动作放进「装备客制」，可选的 `VALUE` 指定当前值对应的属性键。普通装备操作用 `ui::action`，显示在装备箱和更换装备的操作菜单。
- `ui.text_input` 打开与装备组合命名共用的单字段输入框。长度为 1 至 26 个 UTF-16 码元，装备名称最多 12 个。确认时向 `on_submit` 交付一次文本，取消直接关闭。无需额外窗口或草稿缓存。
- 自绘窗口可在 Forge ImGui 帧内使用 `ui.label(text)`、`ui.button(c"确认").on_click(msg)`。手柄输入可按 `ui.confirm`、`ui.alternate` 调用 `ui.send(msg)`，B 由宿主处理。一次绘制只接受首个事件。渲染回调不得访问 GU 或保留临时引用。
- `Effect::SetString` 请求宿主修改属性，`Effect::Close` 关闭，`Effect::None` 保持当前页面。游戏线程检查实例、版本和编辑权限后提交。关闭或过期的请求会丢弃。
- 直接生产扣款成功后，游戏线程调用 `feature::Hook::Crafted(craft)`。生产回调通过 `model.options("model")` 枚举去重的同类模型，用 `out.set_string` 初始化实例。

| 属性键 | 值与效果 |
| --- | --- |
| `"name"` | 实例的当前名称，最多 12 个 UTF-16 单元 |
| `"model"` | 基础模型对应的同类装备定义 ID。手动幻化优先，清除后回到该模型 |
| `"feature.note"` 等路径 | 当前特性中的字符串字段。写入要求模板允许 `SetString` |
| `"base.name"`、`"base.model"`、`"base.feature.note"` | 装备定义的原始值，只读 |

API 只传 UTF-8 键，宿主解析为[核心的 `Stat`](../equipment-newtype-core/src/stat.rs)。传入 `None` 只撤销当前特性对目标的赋值。完整示例见[褪色者的登记入口](../../plugins/tarnished/src/newtype.rs)和[仿身泪滴的生产与赐名](../../plugins/tarnished/src/newtype/mimic.rs)。

## 武器专用面板

面板读取当前试穿、已装备或队友快照中的武器。通过 `Region::get("name")` 读取当前名称，`get("base.name")` 读取装备定义的原名。`get("feature.<字段>")` 返回本面板所注册特性的顶层字符串或枚举标识。没有匹配值时返回 `None`。

`PanelsV1` 在原有区域结构末尾追加字符串查询回调，保留旧面板使用的前缀。新客户端在注册前检查服务表与区域长度。宿主版本过旧时跳过面板注册。

[绘制接口](src/panel.rs)由可选服务 `equipment-newtype::PanelsV1`（`NUI1`）提供。缺少面板服务时，`panel::register` 返回 `false`，武器和配方仍可使用。插件在原来的初始化函数里调用 `equipment_newtype_api::register_embedded_pack!(crate::newtype::register)`，内容登记成功后才会调用绘制注册函数。下面以测试特性为例。

```rust
use equipment_newtype_api::panel::{self, Region};

pub(super) fn register() {
    panel::register(c"tonfa:ex", panel::DETAIL | panel::PAGE, c"穿龙棍", draw);
}

extern "C" fn draw(area: &mut Region<'_>) {
    if let Some(ex) = area.parameter(*b"TFEX") {
        let text = alloc::format!("EX {ex}%");
        area.text([0, 0, area.width, 28], 18, panel::WHITE, &text);
    }
}
```

| 位置位 | 可用区域 |
| --- | --- |
| `DETAIL` | 单件武器详情的属性下方 |
| `STATUS` | 人物状态总览中「能力值」的攻击栏 |
| `TREE` | 工房武器树的目标属性下方 |
| `STATS` | 按 X 打开的「能力值」首页的攻击栏 |
| `SUMMARY` | 上述四处各一行 |
| `PAGE` | 内建武器页之后的一页，须提供标题 |

每个特性 ID 可注册一次，用按位或选择多个位置。当前武器快照含该特性才会调用，按 ID 字典序排列。每个摘要位置容纳首个匹配项，每个匹配的 `PAGE` 有自己的页面。匹配与加载顺序、外观和武器类型编号无关。

回调在游戏线程同步运行。个人、预览和队友页都从 `Region` 读取武器的 `kind`、`row`、`registered` 和 `weapon_attack`。攻击力包含该件武器的客制，不含猎人加成。四字节参数通过 `Region::parameter` 查询。坐标原点在区域左上角，`fill` 和 `text` 使用 `[x, y, 宽, 高]` 与 ARGB 色值。按 `width`、`height` 排版，区域外的起点会被忽略，超宽或超高部分会被裁去。回调所属插件须常驻。只在回调内使用区域，避免重入装备服务。宿主复制绘制内容，统一处理翻页、焦点和返回。
