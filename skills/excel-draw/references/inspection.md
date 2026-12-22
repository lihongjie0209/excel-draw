# 增量与检查

从预览中定位实际值、格式和源码。以下命令使用 jq，缺少时可以用任意 JSON 阅读工具。

```sh
jq '.sheets[] | select(.name=="概览") | .rows[].cells[] | select(.address=="J3") | {value,display,rect,style,source,calculationError}' preview.json
excel-draw diff report.tsx report.tsx --before-data sales.json --after-data changed.json > patch.json
jq '{calculation,diagnostics,changed:[.changes[]? | {index,rows:[.rows[]?.index],replaced:has("replace")}]}' patch.json
```

用随附样例验证时，把首条 actual 从 126800 调到 126805，概览 J3 的毛利应从 354600 变为 354605。检查明细 C3、E3、C9、E9 与概览 F3、J3 的变化。不要用样例数字作为其他报表的验收条件。

- `calculation.evaluated` 是参与重算的公式数，`reused` 是复用数。动态引用会扩大重算范围。
- 工作表 index 从 0 开始，行 index 从 1 开始。reset 替换整份预览；replace 替换指定工作表；其余变化按行号覆盖并同步 length。
- 检查 display 和 value 的差别，尤其注意金额精度、百分比、日期和隐藏行列。公式有 calculationError 时不能把原有缓存当作已验证结果。
