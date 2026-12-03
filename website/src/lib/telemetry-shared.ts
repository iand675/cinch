export type StageKey = 'stage0' | 'stage1' | 'stage2' | 'stage3';
export type StageSelection = StageKey | 'all';
export type MetricKey = 'wall' | 'cpu' | 'rss' | 'ir' | 'bin' | 'maxfn';

export interface TelemetryStep {
  argv0: string;
  exit_code: number;
  max_rss_bytes: number;
  name: string;
  sys_cpu_ms: number;
  user_cpu_ms: number;
  wall_ms: number;
}

export interface TelemetryIrStats {
  define_count: number;
  global_count: number;
  max_fn_bytes: number;
  max_fn_name: string;
  pgo_hash_mismatch_warnings: number;
}

export interface TelemetryStage {
  schema: number;
  stage: number;
  timestamp_utc: string;
  config: {
    jobs: number;
    opt_level: number;
    pgo: boolean;
    shards: number;
  };
  host: {
    cores: number;
    machine: string;
    system: string;
  };
  artifacts_bytes: Record<string, number>;
  ir_stats: TelemetryIrStats;
  steps: TelemetryStep[];
  totals: {
    peak_rss_bytes: number;
    sys_cpu_ms: number;
    user_cpu_ms: number;
    wall_ms: number;
  };
}

export interface TelemetrySnapshot {
  schema: number;
  recorded_at: string;
  revision: string;
  label?: string;
  stage0: TelemetryStage;
  stage1: TelemetryStage;
  stage2: TelemetryStage;
  stage3: TelemetryStage;
}

export interface TelemetryThresholds {
  irGrowthPct: number;
  maxFnBytes: number;
  cpkGrowthPct: number;
  rssGrowthPct: number;
  cpuGrowthPct: number;
}

export interface TelemetryDataset {
  schema: 1;
  generatedAt: string;
  thresholds: TelemetryThresholds;
  snapshots: TelemetrySnapshot[];
}

export interface TelemetryThresholdCheck {
  id: string;
  label: string;
  detail: string;
  rule: string;
  status: 'ok' | 'warn';
}

export const TELEMETRY_THRESHOLDS: TelemetryThresholds = {
  irGrowthPct: 25,
  maxFnBytes: 5 * 1024 * 1024,
  cpkGrowthPct: 25,
  rssGrowthPct: 30,
  cpuGrowthPct: 20,
};

export const STAGE_KEYS: StageKey[] = ['stage0', 'stage1', 'stage2', 'stage3'];

export const STAGE_META: Record<
  StageSelection,
  { label: string; shortLabel: string; description: string }
> = {
  stage3: {
    label: 'Stage 3',
    shortLabel: 'S3',
    description: 'Self-hosted fixed point (built by Stage 2 with PGO)',
  },
  stage2: {
    label: 'Stage 2',
    shortLabel: 'S2',
    description: 'Instrumented PGO training + optimized self-hosted build',
  },
  stage1: {
    label: 'Stage 1',
    shortLabel: 'S1',
    description: 'First self-hosted compiler binary emitted by Rust seed',
  },
  stage0: {
    label: 'Stage 0',
    shortLabel: 'S0',
    description: 'Rust seed bootstrap binary (`cargo build --release`)',
  },
  all: {
    label: 'All stages',
    shortLabel: 'ALL',
    description: 'Combined Stage 0 -> 3 ladder totals & per-stage overlay',
  },
};

export const METRIC_META: Record<
  MetricKey,
  { label: string; shortLabel: string; unit: string; better: 'lower' | 'neutral' }
> = {
  wall: { label: 'Wall clock', shortLabel: 'Wall', unit: 'seconds', better: 'lower' },
  cpu: { label: 'CPU time', shortLabel: 'CPU', unit: 'seconds', better: 'lower' },
  rss: { label: 'Peak RSS', shortLabel: 'Peak RSS', unit: 'GiB', better: 'lower' },
  ir: { label: 'LLVM IR', shortLabel: 'LLVM IR', unit: 'MiB', better: 'lower' },
  bin: { label: 'Binary size', shortLabel: 'Binary', unit: 'MiB', better: 'lower' },
  maxfn: { label: 'Max function IR', shortLabel: 'Max fn', unit: 'MiB', better: 'lower' },
};

export function stageCpuMs(stage: TelemetryStage): number {
  return (stage.totals.user_cpu_ms || 0) + (stage.totals.sys_cpu_ms || 0);
}

export function stageIrBytes(stage: TelemetryStage): number {
  return stage.artifacts_bytes['compiler.ll'] ?? stage.artifacts_bytes['cinch.ll'] ?? 0;
}

export function stageCpkBytes(stage: TelemetryStage): number {
  return (
    (stage.artifacts_bytes['base.cpk'] ?? 0) +
    (stage.artifacts_bytes['compiler.ll.cpk'] ?? 0)
  );
}

export function stageBinBytes(stage: TelemetryStage): number {
  return stage.artifacts_bytes.cinch ?? 0;
}

export function metricValue(
  snapshot: TelemetrySnapshot,
  selection: StageSelection,
  metric: MetricKey,
): number {
  if (selection === 'all') {
    const stages = STAGE_KEYS.map((key) => snapshot[key]);
    switch (metric) {
      case 'wall':
        return stages.reduce((acc, s) => acc + s.totals.wall_ms, 0);
      case 'cpu':
        return stages.reduce((acc, s) => acc + stageCpuMs(s), 0);
      case 'rss':
        return Math.max(...stages.map((s) => s.totals.peak_rss_bytes));
      case 'ir':
        return Math.max(...stages.map((s) => stageIrBytes(s)));
      case 'bin':
        return stageBinBytes(snapshot.stage3);
      case 'maxfn':
        return Math.max(...stages.map((s) => s.ir_stats?.max_fn_bytes ?? 0));
    }
  }
  const stage = snapshot[selection];
  switch (metric) {
    case 'wall':
      return stage.totals.wall_ms;
    case 'cpu':
      return stageCpuMs(stage);
    case 'rss':
      return stage.totals.peak_rss_bytes;
    case 'ir':
      return stageIrBytes(stage);
    case 'bin':
      return stageBinBytes(stage);
    case 'maxfn':
      return stage.ir_stats?.max_fn_bytes ?? 0;
  }
}

export function formatDurationMs(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '0.0s';
  const seconds = ms / 1000;
  if (seconds < 10) return `${seconds.toFixed(2)}s`;
  if (seconds < 600) return `${seconds.toFixed(1)}s`;
  const mins = Math.floor(seconds / 60);
  const rem = seconds - mins * 60;
  return `${mins}m ${rem.toFixed(0).padStart(2, '0')}s`;
}

export function formatSeconds(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '0s';
  return `${(ms / 1000).toFixed(1)}s`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const gib = 1024 * 1024 * 1024;
  const mib = 1024 * 1024;
  const kib = 1024;
  if (bytes >= gib) return `${(bytes / gib).toFixed(2)} GiB`;
  if (bytes >= mib) return `${(bytes / mib).toFixed(1)} MiB`;
  if (bytes >= kib) return `${(bytes / kib).toFixed(1)} KiB`;
  return `${bytes} B`;
}

export function formatMetricValue(metric: MetricKey, raw: number): string {
  switch (metric) {
    case 'wall':
    case 'cpu':
      return formatSeconds(raw);
    case 'rss':
    case 'ir':
    case 'bin':
    case 'maxfn':
      return formatBytes(raw);
  }
}

export function formatTickValue(metric: MetricKey, raw: number): string {
  switch (metric) {
    case 'wall':
    case 'cpu':
      return `${Math.round(raw / 1000)}s`;
    case 'rss':
      return `${(raw / (1024 * 1024 * 1024)).toFixed(1)}G`;
    case 'ir':
    case 'bin':
    case 'maxfn':
      return `${(raw / (1024 * 1024)).toFixed(0)}M`;
  }
}

export function formatShortDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso.slice(0, 10);
  const m = String(date.getUTCMonth() + 1).padStart(2, '0');
  const d = String(date.getUTCDate()).padStart(2, '0');
  const hh = String(date.getUTCHours()).padStart(2, '0');
  const mm = String(date.getUTCMinutes()).padStart(2, '0');
  return `${m}-${d} ${hh}:${mm}`;
}

export function formatFullUtc(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return `${date.toISOString().slice(0, 19).replace('T', ' ')} UTC`;
}

export function formatDelta(
  current: number,
  previous: number | null | undefined,
): { text: string; pct: number | null; kind: 'improved' | 'regressed' | 'neutral' } {
  if (previous === null || previous === undefined || previous <= 0 || current <= 0) {
    return { text: 'baseline', pct: null, kind: 'neutral' };
  }
  const pct = ((current - previous) / previous) * 100;
  if (Math.abs(pct) < 0.05) {
    return { text: '0.0%', pct: 0, kind: 'neutral' };
  }
  const sign = pct > 0 ? '+' : '';
  return {
    text: `${sign}${pct.toFixed(1)}%`,
    pct,
    kind: pct < 0 ? 'improved' : 'regressed',
  };
}

export function evaluateThresholds(
  current: TelemetrySnapshot,
  previous: TelemetrySnapshot | null,
  thresholds: TelemetryThresholds = TELEMETRY_THRESHOLDS,
): TelemetryThresholdCheck[] {
  const checks: TelemetryThresholdCheck[] = [];
  const s1Fn = current.stage1.ir_stats?.max_fn_bytes ?? 0;
  const s3Fn = current.stage3.ir_stats?.max_fn_bytes ?? 0;
  const maxFnBytes = Math.max(s1Fn, s3Fn);
  const maxFnStage = s1Fn >= s3Fn ? current.stage1 : current.stage3;
  const maxFnStageName = s1Fn >= s3Fn ? 'Stage 1' : 'Stage 3';

  checks.push({
    id: 'max-fn-ir',
    label: 'Largest LLVM function IR',
    detail: `${maxFnStageName}: ${formatBytes(maxFnBytes)} (${maxFnStage.ir_stats?.max_fn_name || '—'})`,
    rule: `<= ${formatBytes(thresholds.maxFnBytes)}`,
    status: maxFnBytes > thresholds.maxFnBytes ? 'warn' : 'ok',
  });

  const pgoWarnings =
    (current.stage2.ir_stats?.pgo_hash_mismatch_warnings ?? 0) +
    (current.stage3.ir_stats?.pgo_hash_mismatch_warnings ?? 0);
  checks.push({
    id: 'pgo-mismatch',
    label: 'PGO hash mismatch warnings',
    detail: `Stage 2 + Stage 3: ${pgoWarnings}`,
    rule: '0 warnings',
    status: pgoWarnings > 0 ? 'warn' : 'ok',
  });

  if (previous) {
    const prevS3Ir = stageIrBytes(previous.stage3);
    const currS3Ir = stageIrBytes(current.stage3);
    const irPct = prevS3Ir > 0 ? ((currS3Ir - prevS3Ir) / prevS3Ir) * 100 : 0;
    checks.push({
      id: 'stage3-ir-growth',
      label: 'Stage 3 compiler.ll size delta',
      detail: `${formatBytes(currS3Ir)} (${irPct >= 0 ? '+' : ''}${irPct.toFixed(1)}% vs prev)`,
      rule: `<= +${thresholds.irGrowthPct}%`,
      status: irPct > thresholds.irGrowthPct ? 'warn' : 'ok',
    });

    const prevCpk = stageCpkBytes(previous.stage3);
    const currCpk = stageCpkBytes(current.stage3);
    const cpkPct = prevCpk > 0 ? ((currCpk - prevCpk) / prevCpk) * 100 : 0;
    checks.push({
      id: 'stage3-cpk-growth',
      label: 'Stage 3 .cpk bundle delta',
      detail: `${formatBytes(currCpk)} (${cpkPct >= 0 ? '+' : ''}${cpkPct.toFixed(1)}% vs prev)`,
      rule: `<= +${thresholds.cpkGrowthPct}%`,
      status: cpkPct > thresholds.cpkGrowthPct ? 'warn' : 'ok',
    });

    const prevRss = snapshotMaxRss(previous);
    const currRss = snapshotMaxRss(current);
    const rssPct = prevRss > 0 ? ((currRss - prevRss) / prevRss) * 100 : 0;
    checks.push({
      id: 'peak-rss-growth',
      label: 'Ladder peak RSS delta',
      detail: `${formatBytes(currRss)} (${rssPct >= 0 ? '+' : ''}${rssPct.toFixed(1)}% vs prev)`,
      rule: `<= +${thresholds.rssGrowthPct}%`,
      status: rssPct > thresholds.rssGrowthPct ? 'warn' : 'ok',
    });

    const prevS3Cpu = stageCpuMs(previous.stage3);
    const currS3Cpu = stageCpuMs(current.stage3);
    const cpuPct = prevS3Cpu > 0 ? ((currS3Cpu - prevS3Cpu) / prevS3Cpu) * 100 : 0;
    checks.push({
      id: 'stage3-cpu-growth',
      label: 'Stage 3 CPU time delta',
      detail: `${formatSeconds(currS3Cpu)} (${cpuPct >= 0 ? '+' : ''}${cpuPct.toFixed(1)}% vs prev)`,
      rule: `<= +${thresholds.cpuGrowthPct}%`,
      status: cpuPct > thresholds.cpuGrowthPct ? 'warn' : 'ok',
    });
  }

  return checks;
}

export function snapshotMaxRss(snapshot: TelemetrySnapshot): number {
  return Math.max(
    snapshot.stage0.totals.peak_rss_bytes,
    snapshot.stage1.totals.peak_rss_bytes,
    snapshot.stage2.totals.peak_rss_bytes,
    snapshot.stage3.totals.peak_rss_bytes,
  );
}
