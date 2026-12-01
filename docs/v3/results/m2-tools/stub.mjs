// Loopback stand-in for the OpenAI models endpoint (M2 installer test).
// GET /v1/models: 200 with two models for the fake key, 401 for anything else.
// Logs every request (method, path, and whether the bearer matched) as JSONL.
import http from 'node:http';
import fs from 'node:fs';

const [port = '18787', log = 'stub.jsonl'] = process.argv.slice(2);
const FAKE = 'sk-test-m2-fake-key-0000000000000000';

http
  .createServer((req, res) => {
    const auth = req.headers.authorization || '';
    const ok = auth === `Bearer ${FAKE}`;
    fs.appendFileSync(
      log,
      JSON.stringify({ t: Date.now(), method: req.method, url: req.url, bearer_matches: ok, has_auth: !!auth }) + '\n',
    );
    if (req.method === 'GET' && req.url === '/v1/models') {
      res.writeHead(ok ? 200 : 401, { 'content-type': 'application/json' });
      res.end(
        ok
          ? JSON.stringify({ object: 'list', data: [{ id: 'gpt-stub-a', object: 'model' }, { id: 'gpt-stub-b', object: 'model' }] })
          : JSON.stringify({ error: { message: 'bad key', type: 'invalid_request_error' } }),
      );
      return;
    }
    res.writeHead(404);
    res.end();
  })
  .listen(Number(port), '127.0.0.1', () => console.log(`stub on 127.0.0.1:${port}`));
