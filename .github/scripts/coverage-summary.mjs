#!/usr/bin/env node
// Prints a Markdown coverage table from the Python engine (`coverage.json`) and Rust IDE
// (`cargo llvm-cov report --json --summary-only`) summaries. A missing file shows as "not available".
//
// Usage: node coverage-summary.mjs <python coverage.json> <rust summary.json>

import { readFileSync } from 'node:fs';

const [pythonPath, rustPath] = process.argv.slice(2);

function readJson(path) {
  try {
    return JSON.parse(readFileSync(path, 'utf8'));
  } catch {
    return null;
  }
}

function cell(metric) {
  if (!metric || !metric.count) return '–';
  const pct = (100 * metric.covered) / metric.count;
  return `${pct.toFixed(1)}% <sub>(${metric.covered}/${metric.count})</sub>`;
}

/** [lines, functions, branches] as `{ covered, count }`, or null. */
function pythonMetrics(summary) {
  const t = summary?.totals;
  if (!t) return null;
  const lines = t.num_statements
    ? { covered: t.covered_lines ?? 0, count: t.num_statements }
    : null;
  const branches = t.num_branches
    ? { covered: t.covered_branches ?? 0, count: t.num_branches }
    : null;
  // coverage.py does not report function coverage.
  return [lines, null, branches];
}

function rustMetrics(summary) {
  const t = summary?.data?.[0]?.totals;
  if (!t) return null;
  // llvm-cov only reports branches with `--branch` (nightly); regions are the closest equivalent.
  return [t.lines, t.functions, t.branches?.count ? t.branches : t.regions];
}

const suites = [
  ['Engine (Python)', pythonMetrics(readJson(pythonPath))],
  ['IDE (Rust)', rustMetrics(readJson(rustPath))],
];

const lines = [
  '## Coverage',
  '',
  '| Suite | Lines | Functions | Branches / regions |',
  '| --- | ---: | ---: | ---: |',
];
for (const [name, metrics] of suites) {
  lines.push(metrics ? `| ${name} | ${metrics.map(cell).join(' | ')} |` : `| ${name} | not available | | |`);
}
lines.push('', '<sub>Python does not report function coverage; Rust counts regions instead of branches. HTML reports are in the run artifacts.</sub>');

console.log(lines.join('\n'));
