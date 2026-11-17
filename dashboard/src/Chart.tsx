import { useEffect, useRef } from "react";
import uPlot from "uplot";
import "uplot/dist/uPlot.min.css";
import type { Valuation } from "../server/types";
const date = (s: number) =>
  new Intl.DateTimeFormat("fr-FR", {
    timeZone: "Europe/Paris",
    day: "2-digit",
    month: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  }).format(s * 1000);
export function Chart({
  rows,
  kind,
}: {
  rows: Valuation[];
  kind: "capital" | "pnl" | "drawdown";
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!ref.current || !rows.length) return;
    const sorted = [...rows].sort(
      (a, b) =>
        Date.parse(a.recorded_at) - Date.parse(b.recorded_at) ||
        Number(a.id) - Number(b.id),
    );
    // uPlot requires strictly increasing x: preserve the final persisted row for identical timestamps.
    const points = [
      ...new Map(
        sorted.map((r) => [Date.parse(r.recorded_at) / 1000, r]),
      ).values(),
    ];
    const fields =
      kind === "capital"
        ? (["priced_capital_usdc"] as const)
        : kind === "pnl"
          ? (["realized_usdc", "unrealized_priced_usdc"] as const)
          : (["max_drawdown"] as const);
    const names =
      kind === "capital"
        ? ["Capital cotable · USDC"]
        : kind === "pnl"
          ? ["Réalisé · USDC", "Latent cotable · USDC"]
          : ["Drawdown maximal observé · %"];
    const data: uPlot.AlignedData = [
      points.map((r) => Date.parse(r.recorded_at) / 1000),
      ...fields.map((field) =>
        points.map((r) => {
          const v = r.summary[field];
          if (
            v === null ||
            ((kind === "capital" || kind === "drawdown") && !r.summary.reliable)
          )
            return null;
          return Number(v) * (kind === "drawdown" ? 100 : 1);
        }),
      ),
    ];
    const colors = ["#58e4bf", "#a49bff"];
    const chart = new uPlot(
      {
        width: ref.current.clientWidth,
        height: kind === "drawdown" ? 190 : 270,
        cursor: { drag: { x: false, y: false } },
        scales: {
          x: {
            time: false,
            range: (_u, min, max) =>
              min === max ? [min - 30, max + 30] : [min, max],
          },
        },
        axes: [
          {
            stroke: "#8997aa",
            grid: { stroke: "#202c3c" },
            values: (_u, ticks) => ticks.map(date),
            size: 50,
          },
          { stroke: "#8997aa", grid: { stroke: "#202c3c" }, size: 70 },
        ],
        series: [
          { label: "Paris", value: (_u, v) => date(v) },
          ...fields.map((_f, i) => ({
            label: names[i],
            stroke: colors[i],
            width: 0,
            points: { show: true, size: 5, fill: colors[i] },
            value: (_u: uPlot, v: number | null) =>
              v == null
                ? "Indisponible"
                : new Intl.NumberFormat("fr-FR", {
                    maximumFractionDigits: 6,
                  }).format(v),
          })),
        ],
      },
      data,
      ref.current,
    );
    const observer = new ResizeObserver(([entry]) =>
      chart.setSize({
        width: entry.contentRect.width,
        height: kind === "drawdown" ? 190 : 270,
      }),
    );
    observer.observe(ref.current);
    return () => {
      observer.disconnect();
      chart.destroy();
    };
  }, [rows, kind]);
  return rows.length ? (
    <div className="plot" ref={ref} />
  ) : (
    <div className="empty">
      Aucune valorisation enregistrée. Le moteur paper persiste ses marks
      environ chaque minute lorsqu’il est activé.
    </div>
  );
}
