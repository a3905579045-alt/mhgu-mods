# mhgu-ui

[设计目标](../../docs/design/mhgu-ui.md) · [菜单接入](../../plugins/equipment-newtype/src/menu/panels.rs) · [场景测试](tests/ui_scenarios.rs)

不依赖游戏进程的 `no_std + alloc` UI 状态库。调用方提供稳定的页签和行 ID、可见行数、业务版本与输入动作，负责绘制和实际交易。

1. 用 `UiState::sync_tabs`、`sync_tab_items` 更新可见列表或网格。翻页和排序后按 ID 恢复焦点，删除选中项时选择邻近行。
2. `handle_action` 只处理当前层。弹窗独占输入，确认发出一次提交事件，调用方通过 `resolve_command` 反馈结果。数据版本变化后旧预览不能提交。
3. 使用 `visible_range` 取得可见行。表格通过 `TableComparison` 按行键和字段比较，支持缺项提示和按变化排序。关闭菜单后由宿主接管输入。

[Canvas](src/canvas.rs) 将纯色或渐变矩形、路径、文字记录为绘制指令，支持文字限宽、截断和中文分行。换行时优先保留完整的正负数、百分比与小数倍率。上层指定坐标、颜色和字体大小，调用方负责渲染和输入。宿主端测试不依赖 Forge。

[首个使用方](../../plugins/equipment-newtype/src/menu/panels/overlay.rs)按输入或数值变化生成画面，在渲染回调中按比例居中绘制。Newtype 用同一套画布处理装备管理、个人状态、工房和商店。绘制不可用时，[应急入口](../../plugins/equipment-newtype/src/menu.rs)只允许从装备管理切回 Classic。

## 鼠标输入

[指针模块](src/pointer.rs)在 ARM32 上通过 [SDK 弱导入](../mhgu-sdk/src/mouse.rs) 读取鼠标。宿主缺少读取或释放捕获接口时，`Mouse::open()` 返回 `None`，菜单沿用手柄输入。缺少滚轮查询时仍可悬停和点击。

1. 游戏线程打开菜单时调用一次 `Mouse::open()`，子菜单沿用同一个对象。关闭、强退或进入系统键盘时释放。
2. 绘制时用同一矩形调用 `canvas.hits.add(rect, Target::Row(index))` 等方法。命中按绘制顺序从后往前查找。弹窗绘制前调用 `canvas.hits.modal()` 清空下层区域。
3. 游戏线程用最近一帧的 `hits`、绘制时的 `Viewport::fit(width, height)` 和本帧是否有手柄输入调用 `Mouse::poll`。将返回的悬停、点击、返回或滚轮事件交给已有菜单控制器。手柄优先，静止鼠标不改变焦点。
4. 独立 ImGui 窗口可读取 `Mouse::last()`，取得最近一次采样的设计坐标和按键状态。它不轮询主机，转换回画面坐标时使用与画布一致的缩放和偏移。
5. 纯 Rust 回放可直接使用 `Pointer::update` 和 [测试样例](tests/pointer.rs)。坐标按 MHGURecomp 默认的居中 HUD 映射。

```sh
cargo test --manifest-path crates/mhgu-ui/Cargo.toml
```
