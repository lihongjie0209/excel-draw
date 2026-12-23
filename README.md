# Excel Draw

用 JSX/TSX 和 JSON 数据生成可编辑的 Excel 工作簿。示例 [月度经营报表](examples/report.tsx) 使用共享组件生成两张中文表，包含原生柱状图、合并表头、筛选、冻结窗格、跨表引用和缓存公式结果。

## 安装

```sh
cargo install excel-draw --version '=0.1.0' --locked
excel-draw --version
excel-draw skill install ~/.agents/skills
```

命令行程序、示例和 Skill 也可从 [GitHub Releases](https://github.com/lihongjie0209/excel-draw/releases) 下载。该项目使用 MIT 许可。

## 本地使用

构建使用 Rust 1.96。运行 CLI 无需 Node.js、Office 或浏览器。下列命令从仓库根目录执行。

```sh
cargo build --locked
cargo run -- check examples/report.tsx --strict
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
    <Row><Cell>合计</Cell><Cell formula="=SUM(B2:B3)" /></Row>
  </Worksheet>
</Workbook>;
```

## Rust 嵌入

服务端依赖 [excel-draw-core](https://crates.io/crates/excel-draw-core) 的精确版本。

```toml
[dependencies]
excel-draw-core = "=0.1.0"
serde_json = "1"
anyhow = "1"
```

CLI 只解析参数和处理文件读写，服务端可直接使用以下 API。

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

## 计算、预览与增量更新

一个工作区长期持有一个 Project。它按规范路径和源码复用 OXC 转译结果，每次编译创建新的 QuickJS 上下文。Document 保存校验过的 IR 和首次分析结果。可直接借用 `snapshot()`，`preview()` 返回 JSON 副本。导出与预览共享同一次计算，无须重新执行脚本。

- `sheets` 中每张表包含 `grid`、`rows`、`merges` 和 `objects`。grid 记录行高、列宽、冻结行列和网格范围。普通宽高使用 96 dpi 像素，隐藏行列占零像素。自动列宽为估算值。图表、列定义和条件格式等位于 objects，不参与数据网格边界计算。
- `rows[].index` 和 `cells[].column` 从 1 开始。每格有 A1 地址、原始 props 和 children、相对源码位置 source、计算值 value、格式化文本 display、样式 style 和合并后的像素范围 rect。基础样式按列、行、单元格顺序覆盖。数值常量的 cellIs 条件格式可以修改显示样式，其他规则保留原声明。主题色、复杂自定义格式、文字自动换行及图表的最终呈现以 Excel 为准。
- IronCalc 计算常用标量公式和跨表引用。成功计算的值会更新 XLSX 的缓存，保留原生公式。计算错误位于 diagnostics 和单元格 calculationError。未支持的公式、循环引用和数组溢出需要在 Excel 中复核。未能计算时可能保留源缓存或写入默认值。不要把这些值视为已验证的计算结果。
- `check --strict` 遇到公式诊断返回非零退出码。默认 check 输出诊断，允许未支持的 Excel 函数。写入兼容性另用 build 验证。`Document::ir()` 对应 [IR 协议](spec/ir-v1.schema.json)，属性见 [DSL 参考](docs/dsl.md)。

### 编辑器调用

```rust
let mut session = excel_draw_core::Session::default();
let first = session.update(project.compile("report.tsx", &initial_data)?);
let patch = session.update(project.compile("report.tsx", &changed_data)?);
let bytes = session.current().unwrap().xlsx()?;
```

将尚未预览过的新文档交给 Session。修改数据时，常用标量公式依据单元格和范围依赖传递失效，未受影响的结果复用。动态引用、未知函数、数组和工作表结构变化会扩大重算范围。仍需重新求值 TSX、建立网格和比较快照。Session 不会跳过这些步骤。编译失败时无需更新 Session，旧快照可继续使用。

首次返回 reset。后续响应包含 base、revision、calculation、diagnostics。客户端修订号匹配 base 后才应用 changes。index 是从 0 开始的工作表序号。结构变化时 replace 替换整张表，普通修改按行 index 覆盖后同步 length。工作簿级结构变化使用 reset。串行提交最新结果，避免旧任务覆盖新编辑。

```sh
cargo run -- diff examples/report.tsx examples/report.tsx --before-data examples/sales.json --after-data changed.json
```

## Excel Draw Skill

见 [技能入口](skills/excel-draw/SKILL.md)。CLI 自带技能、参考资料和示例。运行 `excel-draw skill install ~/.agents/skills` 安装到新目录。已有同名目录时安装器会退出，避免覆盖改动。使用 `$excel-draw` 指定技能。

## 约束与验证

运行 `cargo test --workspace --locked`。集成测试覆盖历史样例、编辑缓冲区、工作区边界、合并坐标以及中文表名和图表的往返。105 份参考样例全部能写入，103 份可逆向后再次写入。复杂次坐标轴和自定义标签的两个例子在 reverse 时明确报错。能往返编译不等于任意外部文件均可无损转换。

只运行可信代码。OXC 不提供完整 TypeScript 类型检查。QuickJS 设置了 128 MiB 堆限制、2 MiB 栈限制和 10 秒中断检查。限制只作用于脚本引擎，不能替代服务端进程隔离。预览或导出需要在后台工作线程执行。

## 来源

独立仓库。工作簿校验、OOXML 编解码、JSX 节点和测试样例改编自本地 xlsx-jsx（2f31383，原项目标注 MIT），仍接受其模块名。TSX 转换及相对模块加载参考本地 svg-draw 的 OXC / QuickJS 实现。两个源项目均不作为运行时依赖。

## 发布

- 推送到 main 和提交 PR 时运行工作区测试。标签发布还会构建 Windows x64、Linux x64 和 macOS ARM64 程序，每个平台都会运行真实报表测试。
- 同步更新根 Cargo.toml 的工作区版本和精确依赖 `excel-draw-core`、Cargo.lock 及 README 安装示例。开发工作区使用 Cargo patch 协同验证未发布的核心，发布后的 CLI 只引用 crates.io 上的对应固定版本。
- 在 main 提交版本变更后推送 `v<版本>` 标签。GitHub Actions 的 [release.yml](.github/workflows/release.yml) 通过 crates.io Trusted Publishing 先发布核心库，再验证并发布 CLI，随后在独立目录从注册表安装验收。两个包都授权给 `lihongjie0209/excel-draw` 的该工作流，无需长期 Token。
- 同一标签允许重试。已发布版本会跳过上传。发布物包括三个原生程序包、独立 Skill 压缩包和 SHA256SUMS。
