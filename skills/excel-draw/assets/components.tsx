import { Row, Cell } from "@excel-draw/core";

export function Heading({ title, span = 5 }: { title: string; span?: number }) {
  return <Row height={38}>
    <Cell columnSpan={span} bold fontSize={17} fillColor="#12324B" fontColor="#FFFFFF"
      horizontalAlign="left" verticalAlign="center" indent={1}>{title}</Cell>
  </Row>;
}

export function Labels({ names }: { names: string[] }) {
  return <Row height={26}>{names.map(name =>
    <Cell bold fillColor="#09796C" fontColor="#FFFFFF"
      horizontalAlign="center" verticalAlign="center">{name}</Cell>
  )}</Row>;
}

export const amount = { numberFormat: '#,##0.00;[Red](#,##0.00);"-"' };
export const total = { bold: true, fillColor: "#D5F1E9", fontColor: "#075A51", verticalAlign: "center" };
