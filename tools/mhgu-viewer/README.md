# 猎境 · MHGU 离线预览器

在同一视口预览 GU 模型、猎人防具、动作、粒子和贴图。适合调整技能特效的挂点、时机和外观。工具只读本地资源，和游戏进程相互独立。无需加载插件、进入任务或读取存档。

## 启动

在仓库根目录执行。首次构建需要 Rust 和 Cargo 依赖，发布版将界面与着色器嵌入一个程序。运行时只需要支持 WebGL 2 的浏览器。

```sh
cargo build --release --locked --manifest-path tools/mhgu-viewer/Cargo.toml
tools/mhgu-viewer/target/release/mhgu-viewer
```

默认自动打开 [本机预览器](http://127.0.0.1:7815/)。只监听本机，终端按 Ctrl+C 退出。macOS 也可在首次构建后双击 [run.command](run.command) 打开。依赖已缓存时可给 Cargo 加 `--offline`。

- 默认从 `MHGU_ROMFS` 或仓库的 `game_resources/mhgu` 查找原版，从 `plugins/*/dist/*/romfs/nativeNX/arc` 查找本地插件成品，从 `dist/mhgu-viewer/scenes` 查找预设与配套资源。启动时扫描 ARC 目录和可用的中文名称表，打开资源时按需解压。
- 显式传入 `--root` 会改为只扫描指定输入。可重复传入 RomFS、ARC 目录、单个 ARC 或散装文件。需要原版资源作为依赖时，把原版根也列入。散装资源保留包内相对路径。MRL 和 EAN 随引用解析。
- `--check` 检查索引后退出，`--no-open` 只打印地址，`--port 0` 自动选择本机端口。

```sh
viewer=tools/mhgu-viewer/target/release/mhgu-viewer
"$viewer" --check
"$viewer" --root "$MHGU_ROMFS" --root plugins/tarnished/dist/tarnished/romfs
"$viewer" --root "$MHGU_ROMFS/nativeNX/arc/enemy/em057_00.arc" --port 0
```

## 防具系列特效

[Newtype 防具系列效果表](../../docs/design/newtype-armor-effects.html)中已有 [15 组专属特效](#专属特效) 和 [11 组轻量特效](#轻量特效) 可以单独播放。预览每秒 30 帧，时长和动作经过剪辑。技能条件、倍率与冷却见效果表。

准备本地 GU RomFS 后，在仓库根目录生成预设，再按上节启动猎境。已有预设时可直接打开。下表链接使用默认端口，使用随机端口时可从 **场景 → 本地预设** 进入。

```sh
cargo run --manifest-path tools/mhgu-viewer/Cargo.toml --locked --release --example armor_fx
```

- 在左侧 **预设** 搜索系列或技能名，点选即循环播放。点击视口下方的阶段名暂停在指定帧，左右方向键逐帧检查。右侧可单独隐藏某层，或调节挂点、起始帧和外观。
- 只更新部分效果时，在生成命令后追加场景名，如 `-- gold chain`。点 **刷新资源** 保留当前编辑、镜头和播放位置。改动场景的层序、挂点或阶段标记后，重新点选预设载入新布局。
- [生成器](examples/armor_fx/main.rs)从本机读取大剑粒子模板和太刀动作，生成模型、材质、贴图、EFL 和 PEL，写入 `dist/mhgu-viewer/scenes/armor/` 的公共包、各效果 ARC 和同名 `.scene.json`。防具、武器和怪物由猎境按资源键读取。重生成会覆盖同名文件，手调版本可用 **保存预设** 另存。
- [场景表](examples/armor_fx/scenes.rs)安排演员、镜头和事件时间。[武器模型](examples/armor_fx/scenes/props.rs)和[动作剪辑](examples/armor_fx/action.rs)只用于演示。命中位置由场景给定，播放时不计算碰撞，可能有滑步或穿插。默认命令只更新猎境预设。

[Newtype 打包脚本](../../plugins/equipment-newtype/package.py)调用同一生成器的 `--game <输出.arc>` 入口，将 [游戏分段](examples/armor_fx/game.rs)解包到 `romfs/nativeNX/effect/nt_armor/`。游戏使用 128 像素贴图，预览保留 256 像素。两者共用图层和挂点。游戏包不带演员、演示动作和镜头，按实际发动、维持、命中与解除分段播放。修改图层后可用下列命令检查两端。

```sh
cargo test --locked --manifest-path tools/mhgu-viewer/Cargo.toml --example armor_fx -- --include-ignored
python3 plugins/equipment-newtype/package.py
python3 plugins/equipment-newtype/tests/verify_series_fx.py
```

### 武器对照

在 **预设** 搜索 `compare/`。每组从左到右都是大剑、双刀、轻弩，保持持武姿势，同步播放单人场景的特效和阶段标记。点击下表的技能名可直接对照，点击右列看完整动作。

| 三种握姿 | 观察重点 | 单人动作 |
| --- | --- | --- |
| [胧隐 · 隐袭](http://127.0.0.1:7815/#scenes/armor/compare/feather) | 背羽随躯干展开，拔刀后双臂缠羽，首次命中时在接触点迸出羽刃 | [太刀拔刀](http://127.0.0.1:7815/#scenes/armor/feather) |
| [麒麟 · 雷电缠身](http://127.0.0.1:7815/#scenes/armor/compare/kirin) | 蓝白电丝沿前臂持续螺旋游走，手边有细小电光 | [双刀连斩](http://127.0.0.1:7815/#scenes/armor/kirin) |
| [青电主 · 荷电](http://127.0.0.1:7815/#scenes/armor/compare/charge) | 双手瞬间放电，青绿分叉电弧随后在两臂间歇闪现 | [轻弩射击](http://127.0.0.1:7815/#scenes/armor/charge) |
| [烬灭刃 · 烬灭](http://127.0.0.1:7815/#scenes/armor/compare/cinder) | 两臂浮现熔纹和火星，亲自引爆时粉尘从接触点扩散 | [大剑上挑](http://127.0.0.1:7815/#scenes/armor/cinder) |
| [铠裂 · 研刃](http://127.0.0.1:7815/#scenes/armor/compare/hone) | 成功纳刀时双手同时迸出短促的蓝白火花 | [太刀纳刀](http://127.0.0.1:7815/#scenes/armor/light/hone) |

对照场景只增加 `.scene.json`，直接引用单人场景的 ARC。可在右侧隐藏武器层或切换猎人动作检查挂点。背羽和前臂继承猎人骨骼的旋转，手部火花跟随手腕位置。羽刃和爆燃使用世界坐标，收招后仍留在原落点。对照场景将落点排在每人身侧，方便观察。

### 专属特效

每组 4 秒，范围为第 0–119 帧。

| 直接播放 | 场景名 | 阶段与帧号 |
| --- | --- | --- |
| [钢龙 · 风缠](http://127.0.0.1:7815/#scenes/armor/wind) | `wind` | 起风 9 → 风缠 46 → 散去 102 |
| [天廻龙 · 光鳞](http://127.0.0.1:7815/#scenes/armor/scales) | `scales` | 汇聚 12 → 储存 54 → 消耗 91 → 回复 98 |
| [天彗龙 · 龙气激活](http://127.0.0.1:7815/#scenes/armor/dragon) | `dragon` | 点燃 8 → 喷射 39 → 熄灭 102 |
| [矛碎 · 重盾](http://127.0.0.1:7815/#scenes/armor/shield) | `shield` | 就绪 27 → 受击 63 → 展开 71 → 裂纹 84 → 碎裂 92 |
| [天眼 · 心眼感知](http://127.0.0.1:7815/#scenes/armor/bubble) | `bubble` | 回避 6 → 狐火 38 → 收束 69 → 反击 74 → 引爆 80 |
| [祖龙 · 天雷](http://127.0.0.1:7815/#scenes/armor/thunder) | `thunder` | 引雷 36 → 命中 60 → 落雷 62 → 余电 72 |
| [岚龙 · 天衣无缝](http://127.0.0.1:7815/#scenes/armor/tempest) | `tempest` | 云涌 9 → 水衣 42 → 受伤 82 → 溃散 89 |
| [霞龙 · 霞隐](http://127.0.0.1:7815/#scenes/armor/haze) | `haze` | 残影 9 → 烟化 21 → 霞雾 47 → 消隐 101 |
| [激昂金狮子 · 斗气激昂](http://127.0.0.1:7815/#scenes/armor/fury) | `fury` | 爆发 10 → 斗气 47 → 消退 106 |
| [麒麟 · 雷电缠身](http://127.0.0.1:7815/#scenes/armor/kirin) | `kirin` | 通电 9 → 传导 17 → 缠绕 24 → 消退 108 |
| [青电主 · 荷电](http://127.0.0.1:7815/#scenes/armor/charge) | `charge` | 启动 8 → 放电 10 → 右臂 32 → 左臂 47 → 余电 109 |
| [烬灭刃 · 烬灭](http://127.0.0.1:7815/#scenes/armor/cinder) | `cinder` | 点燃 12 → 熔纹 39 → 火星 59 → 引爆 85 → 粉尘 90 |
| [鏖魔 · 暴走](http://127.0.0.1:7815/#scenes/armor/rage) | `rage` | 一层 14 → 二层 48 → 满层 80 → 喷发 92 |
| [银峰 · 不动如山](http://127.0.0.1:7815/#scenes/armor/frost) | `frost` | 凝霜 12 → 站稳 52 → 结晶 62 → 裂纹 93 → 破冰 100 |
| [胧隐 · 隐袭](http://127.0.0.1:7815/#scenes/armor/feather) | `feather` | 蓄势 17 → 拔刀 35 → 缠羽 48 → 命中 65 → 羽刃 69 → 散羽 78 |

### 轻量特效

每组 3 秒，范围为第 0–89 帧。在 **预设** 搜索 `light/` 可筛出全部轻量特效。短暂的反馈可用 **0.25×** 慢放。资源位于 `dist/mhgu-viewer/scenes/armor/light/`，与专属特效共用上一级的 `common.arc`。

| 直接播放 | 场景名 | 阶段与帧号 |
| --- | --- | --- |
| [金雷公 · 真带电](http://127.0.0.1:7815/#scenes/armor/light/gold) | `gold` | 解放 24 → 放电 26 → 回跳 46 → 余电 66 |
| [电龙 · 连击的心得](http://127.0.0.1:7815/#scenes/armor/light/chain) | `chain` | 第五击 33 → 电光 35 → 消退 39 |
| [独眼 · 百战](http://127.0.0.1:7815/#scenes/armor/light/glare) | `glare` | 一层 14 → 二层 40 → 三层 66 |
| [宝缠 · 宝甲](http://127.0.0.1:7815/#scenes/armor/light/gilt) | `gilt` | 破坏 22 → 汇聚 32 → 满层 44 |
| [怒食恐暴龙 · 永无止境的饥饿](http://127.0.0.1:7815/#scenes/armor/light/hunger) | `hunger` | 汲取 29 → 收拢 34 → 回复 39 |
| [老山龙 · 英雄守护](http://127.0.0.1:7815/#scenes/armor/light/guard) | `guard` | 免伤 31 → 岩甲 34 → 碎屑 39 |
| [铠裂 · 研刃](http://127.0.0.1:7815/#scenes/armor/light/hone) | `hone` | 纳刀 49 → 研刃 52 → 火星 57 |
| [猛爆碎龙 · 临界爆破](http://127.0.0.1:7815/#scenes/armor/light/blast) | `blast` | 引爆 61 → 爆燃 65 → 黏菌 70 → 余火 75 |
| [荒钩爪 · 震颅](http://127.0.0.1:7815/#scenes/armor/light/quake) | `quake` | 命中 61 → 震颅 65 → 余波 69 |
| [白疾风 · 疾风](http://127.0.0.1:7815/#scenes/armor/light/gust) | `gust` | 回避 11 → 掠风 16 → 残影 24 |
| [大雪主 · 飞雪](http://127.0.0.1:7815/#scenes/armor/light/snow) | `snow` | 踏雪 7 → 扬雪 16 → 命中 74 → 迸散 79 |

## 调整一个技能特效

1. 打开 **场景 → 挂点示例**，或使用[挂点示例直达链接](http://127.0.0.1:7815/#example)。示例需要原版资源。雷狼龙防具猎人播放待机动作，胸口和左手分别挂一个可编辑的 EFL。此组合仅用于检查挂点。
2. 在左侧切到 **特效**。点文件名可替换当前特效，点 **＋** 叠加新层。EFL 直接预览发生器，PEL 按条目的组号、选择器和两种遮罩读取 EFL。切换 PEL 条目时图层显示新条目的 EFL 名称。同一文件可以叠加多次。
3. 在右侧选 **跟随目标** 和 **挂点骨骼**。按 B 显示骨骼，选中跟随层后可直接点击目标骨骼。选择世界坐标可以单独查看地面效果。点 **对齐播放头** 让效果从当前帧开始，按需调偏移、角度、缩放、着色和不透明度。勾选 **等比** 可同步缩放三轴。在发生器列表逐个切换显隐。
4. 拖帧标尺或轨道定位，**当前轨道** 只改变播放范围，其他层继续同步显示。动作与特效共用每秒 30 帧的时间轴，EFL 按资源自己的帧率采样。单动作循环保留 LMT 的前奏，整场多轨循环回到起点。轨道短线标记动作事件位的开启帧。
5. **保存预设** 导出场景 JSON，包括相对资源键、图层参数、动作槽、相机和当前帧。重新打包后按 **刷新资源**，当前场景会按原参数重读。**打开预设** 可复现保存的视角和时刻，**截图** 导出纯视口 PNG。导出的预设不包含游戏数据，也不会写入技能配置。

### 场景预设 v1

本地资源库仅索引 `.scene.json` 预设，大小上限 1 MiB。可选的 `title` 和图层上的 `label` 用于显示名称。场景的 `cues` 按帧号递增排列，例如 `[[12,"凝霜"],[62,"结晶"]]`。模型层可用 **显示时长**（`frames`）限定显示帧数，从 `start` 起算，留空时按原动作播放。换手可用相邻的显示区间，例如同一把刀在第 0–24 帧跟随背部，从第 25 帧改跟右手。

## 浏览与操作

搜索框可用空格组合中文名称、来源、文件名和包路径，如 `雷狼龙 m_body`、`天廻龙 em072_00.mod`、`player/quest w00.lmt`、`tarnished starscourge.pel`。中文名来自可用的本地 GU 消息与表，多个名称可指向同一模型。悬停列表项查看来源和完整路径。关联资源按包内完整路径匹配，同包优先，其次是同来源和原版。

| 入口 | 用法 |
| --- | --- |
| 模型 | 打开 MOD 或点 ＋ 加入现有场景。猎人部件可点“预览整套”，共用身体骨架和默认面部。通过“绘制分组”检查部件或辅助网格。 |
| 动作 | 选中目标模型后打开 LMT，在属性栏切换原始槽号。默认关闭根运动，可单独启用。动作文件下拉包含关联的同包动作或猎人动作。 |
| 贴图 | 打开 TEX，在棋盘背景检查透明度，截图按钮可导出原尺寸 PNG，Esc 返回。 |
| 相机 | 左键旋转，右键或 Shift 加左键平移，滚轮缩放。R 重新取景，G 网格，B 骨骼，W 线框，F 全屏。 |
| 播放 | 空格播放或暂停，左右方向键逐帧，Home 回到播放范围起点，L 循环。可直接输入帧号或切换倍速。 |

## 预览边界

- 独立 WebGL 2 渲染采用漫反射贴图、材质初始颜色、透明裁切和常用混合，配合预览照明和投影。材质动画取自动播放的首帧。尚未复现完整游戏着色器、受损状态、表情和所有互斥分组。立方贴图和体纹理只显示首面或首层。
- MOD D4 按绘制记录识别辅助投影，超过四项的蒙皮保留最大四项并归一化。LMT v67 按逻辑骨号驱动，跨物种或不匹配的骨架不会自动重定向。事件标记只用于时间对照。根运动按片段重播，每圈不累加世界位移。
- PEL v15 与 EFL 支持模型粒子和带 EAN 的贴图面片。挂接可实时跟随或采样生成时刻。随机范围采用稳定样本，部分非线性曲线和运动使用近似值。连续发射给出有限的预览窗口，每个特效同刻最多采样 512 个粒子。特殊拖尾、依赖场景目标或游戏控制器的效果仍需实机核对。属性栏会列出跳过的发生器和缺少的依赖。
- 不运行战斗、碰撞、技能判定或联网逻辑。最终颜色、发光强度和触发时刻请在游戏内确认。

## 开发与验证

Rust 负责资源索引、名称、二进制解码与依赖定位。前端按场景、骨骼、粒子采样、WebGL 绘制、资源库和时间轴拆分。调试构建刷新页面即可重读内置清单中的前端文件。更改 Rust 或使用发布版时需要重新构建。

```sh
viewer=tools/mhgu-viewer/Cargo.toml
cargo fmt --manifest-path "$viewer" -- --check
cargo clippy --manifest-path "$viewer" --locked --all-targets -- -D warnings
cargo test --manifest-path "$viewer" --locked --all-targets
node --test tools/mhgu-viewer/tests/*.test.mjs
cargo test --manifest-path crates/mhgu-resource/Cargo.toml --locked --all-features
```

前端单测用 Node 22.18+，无需安装 npm 依赖。已准备本地原版、插件和整合包样本时，可设置 `MHGU_ROMFS`，给两条 Cargo 测试命令加 `-- --include-ignored`。具体 ARC 路径见各模块的本地测试。`armor_fx` 的常规测试检查轻量特效的阶段帧与消散，以及三种握姿的粒子引用、挂点和触发时刻。本地资源测试会逐组读回生成的特效，检查各轨迹、模型、材质、贴图和阶段标记。验证界面时检查挂点示例、骨骼点选、往返拖帧、PEL 条目切换、预设重开、刷新和截图。
