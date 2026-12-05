const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const {
  findWinwsExecutable,
  findZapretRootForExecutable,
  isZapret2Executable,
  parseTasklistCsv,
  getZapret2RuntimeVariables
} = require('../src/zapret-engine');

function temporaryDirectory() {
  return fs.mkdtempSync(path.join(os.tmpdir(), 'zapret-engine-test-'));
}

test('prefers winws2.exe when both engine generations are present', () => {
  const root = temporaryDirectory();
  const bin = path.join(root, 'bin');
  fs.mkdirSync(bin);
  fs.writeFileSync(path.join(bin, 'winws.exe'), '');
  fs.writeFileSync(path.join(bin, 'winws2.exe'), '');

  assert.equal(findWinwsExecutable(root), path.join(bin, 'winws2.exe'));
  assert.equal(isZapret2Executable(path.join(bin, 'winws2.exe')), true);
  assert.equal(isZapret2Executable(path.join(bin, 'winws.exe')), false);
});

test('finds a complete Zapret package for a manually selected executable', () => {
  const root = temporaryDirectory();
  const bin = path.join(root, 'bin');
  fs.mkdirSync(bin);
  fs.writeFileSync(path.join(bin, 'winws2.exe'), '');
  fs.writeFileSync(path.join(root, 'service.bat'), '');
  fs.writeFileSync(path.join(root, 'general.bat'), '');

  assert.equal(findZapretRootForExecutable(path.join(bin, 'winws2.exe')), root);
});

test('recognizes both winws process names in tasklist output', () => {
  const rows = parseTasklistCsv([
    '"winws.exe","123","Console","1","12,345 K"',
    '"winws2.exe","456","Console","1","67,890 K"',
    'INFO: No tasks are running which match the specified criteria.'
  ].join('\r\n'));

  assert.deepEqual(rows.map((row) => [row.ImageName, row.ProcessId, row.MemoryKb]), [
    ['winws.exe', 123, 12345],
    ['winws2.exe', 456, 67890]
  ]);
});

test('Zapret2 YouTube WS defaults to ws-disorder and expands Lua paths', () => {
  const root = temporaryDirectory();
  const utils = path.join(root, 'utils');
  const lua = path.join(root, 'lua');
  fs.mkdirSync(utils);
  fs.mkdirSync(lua);

  const variables = getZapret2RuntimeVariables(utils, lua);
  assert.equal(variables.mode, 'ws-disorder');
  assert.match(variables.options, /wssize-compensate\.lua/);
  assert.match(variables.options, /wssize-retry\.lua/);
  assert.match(variables.profile, /midsld-1/);
  assert.match(variables.profile, /--new/);
});

test('Zapret2 YouTube WS respects disabled and ws-fake modes', () => {
  const root = temporaryDirectory();
  const utils = path.join(root, 'utils');
  const lua = path.join(root, 'lua');
  fs.mkdirSync(utils);
  fs.mkdirSync(lua);

  fs.writeFileSync(path.join(utils, 'youtube_ws.enabled'), 'mode=disabled\r\n');
  const disabled = getZapret2RuntimeVariables(utils, lua);
  assert.equal(disabled.options, '');
  assert.equal(disabled.profile, '');

  fs.writeFileSync(path.join(utils, 'youtube_ws.enabled'), 'mode=ws-fake\r\n');
  const fake = getZapret2RuntimeVariables(utils, lua);
  assert.equal(fake.mode, 'ws-fake');
  assert.match(fake.options, /--blob=gz:0x00000000/);
  assert.match(fake.profile, /tcp_ack=-66000/);
});
