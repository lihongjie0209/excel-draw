# Excel Draw

用 JSX/TSX 和 JSON 数据生成可编辑的 Excel 工作簿。示例 [月度经营报表](examples/report.tsx) 使用共享组件生成两张中文表，包含原生柱状图、合并表头、筛选、冻结窗格、跨表引用和缓存公式结果。

## 本地使用

构建使用 Rust 1.96。运行 CLI 无需 Node.js、Office 或浏览器。下列命令从仓库根目录执行。

```sh
cargo build --locked
cargo run -- check examples/report.tsx
cargo run -- preview examples/report.tsx > preview.json
cargo run -- build examples/report.tsx -o report.xlsx
cargo run -- reverse report.xlsx -o copy.tsx
cargo run -- build copy.tsx -o copy.xlsx
cargo run -- spec --json
```

`build` 和 `reverse` 先写同目录临时文件，目标已存在时需显式传入 `--force`。可用 `--data examples/sales.json` 替换默认导出函数的入参。允许本地相对导入 TSX、JSX、TS、JS、JSON。默认工作区为入口文件所在目录，跨目录共享组件时用 `--root` 指定公共根目录。

```tsx
import { Workbook, Worksheet, Row, Cell } from "@excel-draw/core";

export default <Workbook>
  <Worksheet name="销量" freezeRows={1}>
    <Row><Cell bold>产品</Cell><Cell bold>件数</Cell></Row>
    {["茶", "咖啡"].map((item, i) =>
      <Row><Cell>{item}</Cell><Cell value={i+1} /></Row>
    )}
    <Row><Cell>合计</Cell><Cell formula="=SUM(B2:B3)" formulaResult={3} /></Row>
  </Worksheet>
</Workbook>;
```

## Rust 嵌入

在依赖中通过路径引入 `crates/excel-core`，包名为 `excel-draw-core`。CLI 只解析参数和处理文件读写，服务端可直接使用以下 API。

```rust
use excel_draw_core::Project;
use serde_json::Value;

fn main() -> anyhow::Result<()> {
    let mut project = Project::open("examples")?;
    let document = project.compile("report.tsx", &Value::Null)?;
    let snapshot = document.preview();
    let bytes = document.xlsx()?;
    assert_eq!(snapshot["sheets"][1]["name"], "明细");
    std::fs::write("export.xlsx", bytes)?;

    // 预览尚未保存的共享组件
    let edit = std::fs::read_to_string("examples/components.tsx")?
        .replace("#09796C", "#17468C");
    project.set_buffer("components.tsx", Some(edit))?;
    let draft = project.compile("report.tsx", &Value::Null)?;
    assert_ne!(snapshot, draft.preview());
    project.set_buffer("components.tsx", None)?;
    Ok(())
}
```

一个工作区对应一个长期持有的 Project，按规范路径和源码缓存 OXC 转译结果。每次编译创建新的 QuickJS 上下文并重新求值，避免残留模块状态。Document 保存校验过的 IR，预览、导出不重新执行脚本。编辑器可以保留上次成功的 Document，按变更序号丢弃迟到结果。当前只复用模块转译，尚未做单元格级增量重算。

### 预览数据 v1

- `sheets` 依次列出 Worksheet 和 Chartsheet，包含 `name`、`props`、`rows`、`merges` 和 `objects`。图表、列宽、条件格式等非行节点保存在 objects。rowCount 和 columnCount 描述显式网格及合并或数组覆盖的范围，不含图表的视觉占位。
- `rows[].index` 和 `cells[].column` 从 1 开始。格子带有 A1 地址、原始 props 和 children。值来自 props.value 或子节点，公式及用户传入的缓存值分别在 props.formula 和 props.formulaResult。没有内置 Excel 公式计算器。工作簿在 Excel 中可重算。
- `source` 可用于跳转到相对文件、行号和列号。同一个循环或共享组件产生的多个格子可以共享源码位置，选择时还应记录表名和地址。
- `preview` 提供结构化模型，不负责排版图片、计算条件格式的最终颜色或复刻 Excel 字体度量。Web UI 属于后续阶段。
- `Document::ir()` 对应 [IR 协议](spec/ir-v1.schema.json)。[DSL 参考](docs/dsl.md) 说明详细属性。check 检查 DSL 语义，写入兼容性仍需用 build 验证。

## 约束与验证

运行 `cargo test --workspace --locked`。集成测试覆盖历史样例、编辑缓冲区、工作区边界、合并坐标以及中文表名和图表的往返。105 份参考样例全部能写入，103 份可逆向后再次写入。复杂次坐标轴和自定义标签的两个例子在 reverse 时明确报错。能往返编译不等于任意外部文件均可无损转换。

只运行可信代码。OXC 不提供完整 TypeScript 类型检查。QuickJS 设置了 128 MiB 堆限制、2 MiB 栈限制和 10 秒中断检查。限制只作用于脚本引擎，不能替代服务端进程隔离。预览或导出需要在后台工作线程执行。

## 来源

独立仓库。工作簿校验、OOXML 编解码、JSX 节点和测试样例改编自本地 xlsx-jsx（2f31383，原项目标注 MIT），仍接受其模块名。TSX 转换及相对模块加载参考本地 svg-draw 的 OXC / QuickJS 实现。两个源项目均不作为运行时依赖。
