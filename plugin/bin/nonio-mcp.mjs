#!/usr/bin/env node
// Starts nonio's MCP server for the plugin. An installed `nonio` of the plugin's version comes first: it needs no
// network and writes nothing, so it starts where the host runs MCP servers in a sandbox (Cursor's lets them write
// only to /tmp and may block the network, so `npx` can't fetch the package there). Without one, it falls back to
// `npx -y @websublime/nonio@<version> mcp`, as the plugin did before. NONIO_BIN names a binary to use instead.
//
// stdout carries the MCP protocol: everything here goes to stderr, which the host shows as the server's log.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { delimiter, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const version = JSON.parse(readFileSync(join(here, '..', 'plugin.json'), 'utf8')).version;
const pkg = `@websublime/nonio@${version}`;
const win = process.platform === 'win32';
const log = (line) => process.stderr.write(`nonio launcher: ${line}\n`);

/** The `nonio` binaries to try: NONIO_BIN, then every `nonio` on the PATH, then next to this node (npm i -g). */
function candidates() {
  const names = win ? ['nonio.cmd', 'nonio.exe', 'nonio'] : ['nonio'];
  const dirs = (process.env.PATH ?? '').split(delimiter).filter(Boolean);
  dirs.push(dirname(process.execPath));
  const found = dirs.flatMap((d) => names.map((n) => join(d, n))).filter((p) => existsSync(p));
  return [...(process.env.NONIO_BIN ? [process.env.NONIO_BIN] : []), ...new Set(found)];
}

/** The binary's version, from `nonio --version` ("nonio 0.1.2"), or null if it doesn't run. */
function versionOf(bin) {
  const r = spawnSync(bin, ['--version'], { encoding: 'utf8', shell: win, timeout: 10_000 });
  return r.status === 0 ? r.stdout.trim().split(/\s+/).pop() : null;
}

// The plugin's folder, so nonio knows it is not the person's project when a host starts it there without saying so.
const env = { ...process.env, NONIO_PLUGIN_ROOT: join(here, '..') };

function run(cmd, args) {
  const child = spawn(cmd, args, { stdio: 'inherit', shell: win, env });
  for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(sig, () => child.kill(sig));
  child.on('exit', (code, signal) => process.exit(signal ? 1 : (code ?? 1)));
  return child;
}

function viaNpx(seen) {
  if (seen.length) log(`no nonio ${version} installed (found ${seen.join(', ')}); trying npx`);
  const npx = join(dirname(process.execPath), win ? 'npx.cmd' : 'npx');
  const child = spawn(existsSync(npx) ? npx : 'npx', ['-y', pkg, 'mcp'], { stdio: 'inherit', shell: win, env });
  for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(sig, () => child.kill(sig));
  child.on('error', (e) => log(`npx failed: ${e.message}`));
  child.on('exit', (code, signal) => {
    if (code) {
      log(`npx couldn't start ${pkg}. Install it once outside your editor, then restart the server:`);
      log(`  npm i -g ${pkg} --registry https://registry.npmjs.org`);
    }
    process.exit(signal ? 1 : (code ?? 1));
  });
}

const seen = [];
let bin = null;
for (const b of candidates()) {
  const v = versionOf(b);
  seen.push(`${b} (${v ?? "doesn't run"})`);
  // NONIO_BIN is used whatever its version; a binary found on its own must be the plugin's version.
  if (v && (v === version || b === process.env.NONIO_BIN)) {
    bin = b;
    log(`starting ${b} (${v})`);
    break;
  }
}
if (bin) run(bin, ['mcp']);
else viaNpx(seen);
