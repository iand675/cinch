import { existsSync, readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  TELEMETRY_THRESHOLDS,
  type TelemetryDataset,
  type TelemetrySnapshot,
} from './telemetry-shared';

export * from './telemetry-shared';

function findRepoRoot(): string {
  for (const start of [process.cwd(), path.dirname(fileURLToPath(import.meta.url))]) {
    let dir = path.resolve(start);
    for (let i = 0; i < 8; i++) {
      if (existsSync(path.join(dir, 'compiler', 'evidence', 'other'))) {
        return dir;
      }
      const parent = path.dirname(dir);
      if (parent === dir) break;
      dir = parent;
    }
  }
  return path.resolve(process.cwd(), '..');
}

function isValidSnapshot(value: unknown): value is TelemetrySnapshot {
  if (!value || typeof value !== 'object') return false;
  const candidate = value as Partial<TelemetrySnapshot>;
  return (
    typeof candidate.revision === 'string' &&
    candidate.revision.length > 0 &&
    typeof candidate.recorded_at === 'string' &&
    candidate.recorded_at.length > 0 &&
    Boolean(candidate.stage0 && candidate.stage1 && candidate.stage2 && candidate.stage3)
  );
}

export function loadTelemetryDataset(): TelemetryDataset {
  const repoRoot = findRepoRoot();
  const evidenceDir = path.join(repoRoot, 'compiler', 'evidence', 'other');
  const historyPath = path.join(evidenceDir, 'bootstrap-telemetry-history.jsonl');
  const baselinePath = path.join(evidenceDir, 'bootstrap-telemetry-baseline.json');

  const merged = new Map<string, TelemetrySnapshot>();

  const addSnapshot = (entry: unknown) => {
    if (!isValidSnapshot(entry)) return;
    const key = `${entry.revision}::${entry.recorded_at}`;
    const existing = merged.get(key);
    if (!existing) {
      merged.set(key, entry);
      return;
    }
    if (!existing.label && entry.label) {
      merged.set(key, entry);
    }
  };

  if (existsSync(historyPath)) {
    const raw = readFileSync(historyPath, 'utf8');
    for (const line of raw.split(/\r?\n/)) {
      const trimmed = line.trim();
      if (!trimmed) continue;
      try {
        addSnapshot(JSON.parse(trimmed));
      } catch (err) {
        console.warn('[telemetry] Skipping malformed JSONL line:', String(err));
      }
    }
  }

  if (existsSync(baselinePath)) {
    try {
      addSnapshot(JSON.parse(readFileSync(baselinePath, 'utf8')));
    } catch (err) {
      console.warn('[telemetry] Could not read telemetry baseline JSON:', String(err));
    }
  }

  const snapshots = Array.from(merged.values()).sort(
    (a, b) =>
      a.recorded_at.localeCompare(b.recorded_at) || a.revision.localeCompare(b.revision),
  );

  return {
    schema: 1,
    generatedAt: snapshots.at(-1)?.recorded_at ?? new Date().toISOString(),
    thresholds: TELEMETRY_THRESHOLDS,
    snapshots,
  };
}
