# 组件和报表规则

## 数据与位置

- Workbook 包含有唯一名称的 Worksheet。先声明 Column、ConditionalFormat、Chart 等，再声明 Row。Cell 的行列由出现顺序决定。Column 的 min / max、公式的 A1 引用均从 1 起算。
- 合并使用 `columnSpan` 和 `rowSpan`，后续行自动绕过占用区域。合并 A1:B2 后，第二行首个 Cell 是 C2，无须补两个空白格。
- 数量、金额和比例用数值；百分数 12% 存 0.12，加 `numberFormat="0.0%"`。编码、证件号和长标识使用字符串保留前导零与精度。外部文本用 `value`，不要拼成可执行公式。
- 时间用 `date="2026-01-31"` 或 ISO 本地日期时间。缺失值、零值和错误值分开处理。

## 公式

```tsx
<Row>
  <Cell value={100} />
  <Cell value={80} />
  <Cell formula="=IF(A1=0,0,B1/A1)" numberFormat="0.0%" />
</Row>
```

例子假定 Row 位于首行。表头会改变行号。跨表使用 `formula="='明细'!C9"`，动态范围根据实际首行和条数计算。优先使用实际引用和函数，不为常规标量公式重复维护 formulaResult。比率汇总通常需要使用分子合计除以分母合计，并说明分母为零的处理方法。

## 布局

- 优先用列宽 `widthPixels` 和行高 `height`（磅）。列、行和单元格的同名基础样式依次覆盖。数值用 numberFormat，颜色用 #RRGGBB。标题和表头建立层次，合计行保持清楚，单位放在标题或列名。
- 明细适合 `freezeRows` 与 `autoFilter`。筛选含表头，不含合计。表头合并尽量避开筛选区域。
- 高亮阈值可用 `<ConditionalFormat type="cellIs" range="B2:B9" operator="lessThan" formula1="0" fontColor="#B42424"/>`。数字常量规则可直接看 style。其他条件格式在 objects 中保留声明，以 Excel 实际呈现为准。
- 图表使用 Chart 和 Series，引用真实数据区域。需要逆向时为图表预留默认 64 × 20 像素网格，定制宽高放在图表区域之外。概览和明细可分不同表。
