import { Workbook, Worksheet, Column, Row, Cell, Chart, Series } from "@excel-draw/core";
import { Heading, Labels, amount, total } from "./components";
import sample from "./sales.json";

type Monthly = { month: string; plan: number; actual: number; cost: number };

export default function Report(input?: Monthly[]) {
  const data = input ?? sample;
  if (!data.length) throw new Error("请至少提供一个月的数据");
  const last = data.length + 2;
  const sum = (field: keyof Omit<Monthly,"month">) => data.reduce((v, r) => v + r[field], 0);
  const totals = [sum("plan"), sum("actual"), sum("cost"), sum("actual") - sum("cost")];
  const columns = ["B","C","D","E"];
  const labels = ["目标收入", "实际收入", "成本", "毛利"];
  return <Workbook title="经营分析示例">
    <Worksheet name="概览" showGridlines={false} tabColor="#09796C">
      <Chart type="column" cell="A5" width={704} height={325} title="月度收入与目标（元）">
        {["B","C"].map((col,i) => <Series title={labels[i]} fillColor={i ? "#09796C" : "#A8C4DB"}
          categories={`'明细'!$A$3:$A$${last}`} values={`'明细'!$${col}$3:$${col}$${last}`}/>)}
      </Chart>
      <Heading title="经营概览   /   示例数据" span={11}/>
      <Row height={26}>{["口径",...labels].map((name,i) =>
        <Cell columnSpan={i ? 2 : 3} bold fillColor="#09796C" fontColor="#FFFFFF"
          horizontalAlign="center" verticalAlign="center">{name}</Cell>)}</Row>
      <Row height={32}>
        <Cell columnSpan={3} {...total}>累计（元）</Cell>
        {columns.map((col,i) =>
          <Cell columnSpan={2} {...total} {...amount} formula={`='明细'!${col}${last+1}`} formulaResult={totals[i]}/>)}
      </Row>
    </Worksheet>
    <Worksheet name="明细" showGridlines={false} freezeRows={2} autoFilter={`A2:E${last}`}>
      <Column min={1} max={5} widthPixels={144}/>
      <Heading title="月度明细   /   人民币元"/>
      <Labels names={["月份", ...labels]}/>
      {data.map((r,i) => {
        const style = {fillColor: i % 2 ? "#EFF5F8" : "#FFFFFF", verticalAlign:"center"};
        return <Row height={24}>
          <Cell {...style} horizontalAlign="center">{r.month}</Cell>
          {[r.plan,r.actual,r.cost].map(n => <Cell {...style} {...amount} value={n}/>)}
          <Cell {...style} {...amount} formula={`=C${i+3}-D${i+3}`} formulaResult={r.actual-r.cost}/>
        </Row>;
      })}
      <Row height={30}>
        <Cell {...total}>合计</Cell>
        {columns.map((col,i) => <Cell {...amount} {...total}
          formula={`=SUM(${col}3:${col}${last})`} formulaResult={totals[i]}/>)}
      </Row>
    </Worksheet>
  </Workbook>;
}
