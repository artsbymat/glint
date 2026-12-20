import { mkdirSync, writeFileSync } from "node:fs";
import path from "node:path";
import { entireMetricsCollection } from "@capsizecss/metrics/entireMetricsCollection";

// Follow Quartz's metric selection: use the Latin subset and keep the bold width separately.
const rows = new Map();
const latinWidth = (metrics) => metrics.subsets?.latin?.xWidthAvg ?? metrics.xWidthAvg;
for (const name of Object.keys(entireMetricsCollection).sort()) {
  const metrics = entireMetricsCollection[name];
  const family = metrics.familyName.toLowerCase();
  if (rows.has(family)) continue;
  rows.set(family, [
    metrics.familyName,
    metrics.category ?? "sans-serif",
    metrics.unitsPerEm,
    metrics.ascent,
    metrics.descent,
    metrics.lineGap,
    latinWidth(metrics),
    metrics.variants?.["700"] ? latinWidth(metrics.variants["700"]) : null,
  ]);
}
// Quartz measured Source Sans Pro separately because Source Sans 3 has different metrics.
rows.set("source sans pro", ["Source Sans Pro", "sans-serif", 1000, 984, -273, 0, 418, 443]);

const output = path.resolve(import.meta.dirname, "app/baseline/resources");
mkdirSync(output, { recursive: true });
writeFileSync(path.join(output, "font-metrics.json"), JSON.stringify(Object.fromEntries(rows)));
