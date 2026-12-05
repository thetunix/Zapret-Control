'use strict';

const fs = require('node:fs');
const path = require('node:path');

function findWinwsExecutable(rootDir) {
  const root = path.resolve(rootDir);
  const candidates = [
    path.join(root, 'bin', 'winws2.exe'),
    path.join(root, 'bin', 'winws.exe'),
    path.join(root, 'exe', 'winws2.exe'),
    path.join(root, 'exe', 'winws.exe'),
    path.join(root, 'winws2.exe'),
    path.join(root, 'winws.exe')
  ];
  return candidates.find((file) => fs.existsSync(file)) || null;
}

function findZapretRootForExecutable(exePath) {
  if (!exePath) return null;

  let current = path.dirname(path.resolve(exePath));
  for (let depth = 0; depth < 5; depth += 1) {
    try {
      const hasService = fs.existsSync(path.join(current, 'service.bat'));
      const hasConfigs = fs.readdirSync(current).some((name) => /^general.*\.bat$/i.test(name));
      if (hasService && hasConfigs) return current;
    } catch {}

    const parent = path.dirname(current);
    if (parent === current) break;
    current = parent;
  }

  return null;
}

function isZapret2Executable(exePath) {
  return path.basename(String(exePath || '')).toLowerCase() === 'winws2.exe';
}

function parseTasklistCsv(stdout) {
  const rows = [];

  for (const line of String(stdout).split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!/^"winws2?\.exe"/i.test(trimmed)) continue;

    const cells = trimmed.split('","').map((cell) => cell.replace(/^"|"$/g, ''));
    const pid = Number(cells[1]);
    if (!Number.isFinite(pid)) continue;

    rows.push({
      ImageName: cells[0] || 'winws.exe',
      ProcessId: pid,
      SessionName: cells[2] || '',
      MemoryKb: Number(String(cells[4] || '').replace(/[^\d]/g, '')) || 0
    });
  }

  return rows;
}

function quoteWindowsArg(value) {
  const text = String(value);
  if (!/[ \t"]/g.test(text)) return text;
  return '"' + text.replace(/"/g, '\\"') + '"';
}

function getZapret2RuntimeVariables(utilsDir, luaDir) {
  let requestedMode = 'ws-disorder';

  try {
    const raw = fs.readFileSync(path.join(utilsDir, 'youtube_ws.enabled'), 'utf8');
    const match = raw.match(/^\s*mode\s*=\s*([a-z0-9-]+)\s*$/im);
    if (match) requestedMode = match[1].toLowerCase();
    else if (/^(disabled|ws-fake|ws-disorder|ws-disorder2)$/i.test(raw.trim())) {
      requestedMode = raw.trim().toLowerCase();
    }
  } catch {}

  const actionsByMode = {
    disabled: '',
    'ws-fake': '--lua-desync=fake:blob=gz:tcp_seq=-10000:tcp_ack=-66000:ip_id=zero:repeats=5 --lua-desync=multidisorder:pos=1,midsld:ip_id=zero',
    'ws-disorder': '--lua-desync=multidisorder:pos=1,midsld-1:ip_id=zero',
    'ws-disorder2': '--lua-desync=multidisorder:pos=1,sld+2,midsld+2,endhost-3:ip_id=zero'
  };

  const mode = Object.prototype.hasOwnProperty.call(actionsByMode, requestedMode)
    ? requestedMode
    : 'ws-disorder';

  if (mode === 'disabled') {
    return { mode, options: '', profile: '' };
  }

  const luaInit = (name) => '--lua-init=@' + quoteWindowsArg(path.resolve(luaDir, name));
  const options = [
    '--wf-tcp-empty=1',
    '--ipcache-hostname=1',
    luaInit('wssize-compensate.lua'),
    luaInit('wssize-retry.lua'),
    ...(mode === 'ws-fake' ? ['--blob=gz:0x00000000'] : [])
  ].join(' ');

  const profile = [
    '--name=GooglevideoWS',
    '--filter-tcp=443',
    '--hostlist-domains=googlevideo.com',
    '--payload=all',
    '--in-range=-s1',
    '--lua-desync=wssize_first_retry',
    '--lua-desync=wssize_compensate',
    '--in-range=x',
    '--lua-desync=wssize:wsize=1:scale=1',
    '--payload=tls_client_hello',
    actionsByMode[mode],
    '--new'
  ].filter(Boolean).join(' ');

  return { mode, options, profile };
}

module.exports = {
  findWinwsExecutable,
  findZapretRootForExecutable,
  isZapret2Executable,
  parseTasklistCsv,
  getZapret2RuntimeVariables
};
