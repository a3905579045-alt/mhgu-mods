# Newtype 装备界面交互稿

在本地浏览器打开 [index.html](index.html) 即可操作。整个目录可以离线使用，无需构建或启动游戏。演示数据只保存在当前页面，刷新即可还原。样例按装备 ID 计算技能和系列件数，Newtype 详情页仅在防具上显示强化等级。游戏内已实现的功能见[插件说明](../../../plugins/equipment-newtype/README.md)。

## 试用

- [更换装备](index.html#equip)中选中武器，按 A 打开操作菜单。选择「编辑装饰品」可在原位选孔、试装和镶嵌。按 B 取消试装。
- 用 L、R 依次切换[装备组合](index.html#presets)、[防具幻化](index.html#looks)、[装饰品](index.html#bag)、[铁匠工房](index.html#forge)和[切换系统](index.html#mode)。[武器外观](index.html#weapon)从武器的操作菜单进入。
- 按 L、R 或点击其他标签后，从目标页主列表的第一项开始。切走时放弃试装、未应用的幻化和未登记的组合名称。已穿戴的装备、已应用的幻化和已保存的组合保持不变。
- 在同一页用 ZL、ZR 切换左右栏会保留候选。确认换装后回到刚更换的部位，登记装备组合后选中新行。
- [人物状态](index.html#status)是独立的只读页面，默认显示与装备箱相同的能力值和五项耐性。切至单件详情后可用 X 查看能力值。
- [防具幻化](index.html#looks)中先试穿单件，移到脚部下方的「幻化组合」，按 ZR（键盘 E）进入，选「保存当前搭配」命名保存。选用组合后，可继续调整，按 Y 应用。
- [孔位对照](sockets.html)可切换武器、防具和图标尺寸。[系列效果](series.html)对比火龙两件、铠裂三件的发动条件。

| 操作 | 手柄 | 键盘 |
| --- | --- | --- |
| 选择、列表翻页 | 方向键 | 方向键 |
| 确认、返回 | A、B | Enter、Esc 或 A、B |
| 从任一栏切换标签页 | L、R | L、R |
| 查看能力值 | X | X |
| 切换左右栏，技能栏按确认查看来源 | ZL、ZR | Q、E |
| 当前页面的快捷操作 | Y | Y |

登记组合时，Y 打开自由输入框，Enter 完成，Esc 取消。游戏内调用 GU 系统键盘。预置组合和系列名称只用于演示。

## 维护

在仓库根目录运行 `node --test docs/design/newtype-ui/equipment.test.mjs`，检查能力值面板、六个标签的切换、页内换栏、草稿丢弃和确认后的焦点。

[装备界面](equipment.js)与[系列效果页](series.html)共用装备数据、技能结算和[面板样式](equipment.css)。三个页面都通过 [jewels.js](jewels.js) 绘制散珠、孔座和镶嵌结果。场景图位于 `images/`。调整设计时同步核对[装备规则](../equipment-newtype.md)和[手柄交互](../mhgu-ui.md)。

![四级孔位的散珠、空槽、镶入一级珠和镶入同级珠对照](sockets.svg)
