#!/usr/bin/env node
/** Record real compiler output for landing examples. CINCH selects the compiler;
 * CINCH_CLANG may select Clang 20+. --check compares without writing recordings.
 */
import { existsSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { ROOT, SITE, readText, run } from './website-tools.mjs';

const examples = path.join(SITE, 'src/data/examples');
const output = path.join(examples, 'recordings.json');
const compiler = process.env.CINCH ?? path.join(ROOT, 'compiler/target/release/cinch');
const plan = { 'average-report.cinch': 'run', 'average-unchecked.cinch': 'check', 'average-match.cinch': 'check', 'life.cinch': 'check' };
const recordings = {};
for (const [name, mode] of Object.entries(plan)) {
  const result = run(compiler, [mode, name], { cwd: examples });
  // Runtime cargo progress is not a compiler diagnostic.
  const stderr = result.stderr.split(/\r\n|[\n\r\v\f\x1c-\x1e\x85\u2028\u2029]/).filter((line) => line.startsWith('cinch:')).join('\n');
  recordings[name] = { command: `cinch ${mode} ${name}`, stdout: result.stdout.replaceAll('\r\n', '\n').replaceAll('\r', '\n'), stderr, exit: result.status };
}
const text = JSON.stringify(recordings, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (!existsSync(output) || readText(output) !== text) {
    console.error('recordings.json is stale: re-run npm run examples:record');
    process.exitCode = 1;
  } else console.log(`${Object.keys(recordings).length} recordings match the compiler`);
} else {
  writeFileSync(output, text);
  console.log(`wrote ${path.relative(SITE, output)}`);
}
