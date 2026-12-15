import test from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { sanitizeRecord } from './bin/studio-manager.mjs';

test('a resposta de descoberta omite o segredo da sessão', () => {
  const record = { instance_id: 'test', session_token: 'placeholder' };
  const result = sanitizeRecord(record, 'test');
  assert.deepEqual(result, { instance_id: 'test', active_in_mcp: true });
});

test('stdio inicializa o Forma e anuncia as sete ferramentas', {timeout: 20000}, async t => {
  const server = fileURLToPath(new URL('./bin/forma-mcp.mjs', import.meta.url));
  const child = spawn(process.execPath, [server], {stdio: ['pipe','pipe','inherit']});
  t.after(() => { child.stdin.end(); if (child.exitCode === null) child.kill(); });
  const lines = createInterface({input: child.stdout})[Symbol.asyncIterator]();
  async function rpc(id, method, params) {
    child.stdin.write(JSON.stringify({jsonrpc: '2.0', id, method, params}) + '\n');
    if (id === undefined) return;
    const line = await lines.next();
    assert.equal(line.done, false);
    const reply = JSON.parse(line.value);
    assert.equal(reply.id, id);
    assert.equal(reply.error, undefined);
    return reply.result;
  }
  const init = await rpc(1, 'initialize', {protocolVersion:'2024-11-05', capabilities:{}, clientInfo:{name:'smoke',version:'1'}});
  assert.ok(init.capabilities.tools);
  await rpc(undefined, 'notifications/initialized', {});
  const {tools} = await rpc(2, 'tools/list', {});
  assert.deepEqual(tools.map(t => t.name).sort(), ['animate','eval','export','inspect','studio','tx','vfx']);
});
