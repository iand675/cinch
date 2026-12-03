import type { APIRoute } from 'astro';
import { loadTelemetryDataset } from '../../lib/telemetry';

export const GET: APIRoute = () => {
  const dataset = loadTelemetryDataset();
  return new Response(JSON.stringify(dataset, null, 2) + '\n', {
    headers: {
      'Content-Type': 'application/json; charset=utf-8',
    },
  });
};
