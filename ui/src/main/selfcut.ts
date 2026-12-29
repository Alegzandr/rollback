// Hands a moment over to SelfCut, which edits it in the browser. Nothing leaves this PC: the page
// asks for the file on 127.0.0.1, with a ticket that only the link it was opened with holds.
//
// The contract, shared with docs/receive-clip.md of SelfCut:
//   the link      SITE#receive=PORT.TICKET
//   the request   GET http://127.0.0.1:PORT/v1/clip, Authorization: Bearer TICKET
//   the answer    the bytes, and the name in X-File-Name, through encodeURIComponent

import { randomBytes, timingSafeEqual } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { rm, stat } from 'node:fs/promises';
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';

/** The only ones that SelfCut accepts. */
const PORTS = [47821, 47822, 47823];
const PATH = '/v1/clip';
/** Long enough to answer the question of the browser, the first time. */
const LIFE_MS = 5 * 60_000;

export interface Handover {
  /** What the browser has to open. */
  link: string;
  /** The file was taken, the time ran out, or it was closed. The door is shut. */
  over: Promise<void>;
  close(): void;
}

/** Opens the door for one transfer. The file is deleted once it is over. */
export async function offer(file: string, name: string, site: string, life = LIFE_MS): Promise<Handover> {
  const ticket = randomBytes(32).toString('base64url');
  const origin = new URL(site).origin;
  const { size } = await stat(file);
  const server = createServer({ requestTimeout: 10_000 });
  const port = await listen(server);

  let end = () => {};
  const over = new Promise<void>((resolve) => (end = resolve)).then(async () => {
    clearTimeout(timer);
    server.close();
    server.closeAllConnections();
    await rm(file, { force: true, maxRetries: 5 }).catch(() => {});
  });
  const timer = setTimeout(end, life);

  server.on('request', (request, response) => {
    const refusal = refuse(request, origin, `127.0.0.1:${port}`, ticket);
    if (refusal !== 403) allow(response, origin);
    if (refusal) return void response.writeHead(refusal).end();
    response.writeHead(200, {
      'Content-Type': 'video/mp4',
      'Content-Length': size,
      'Content-Disposition': 'attachment',
      'Cache-Control': 'no-store',
      'X-File-Name': encodeURIComponent(name),
    });
    const stream = createReadStream(file, { highWaterMark: 1024 * 1024 });
    stream.on('error', () => response.destroy());
    // Interrupted, the transfer can start again as long as the ticket lives.
    response.on('close', () => {
      stream.destroy();
      if (response.writableFinished) end();
    });
    stream.pipe(response);
  });
  return { link: `${site}#receive=${port}.${ticket}`, over, close: end };
}

async function listen(server: Server): Promise<number> {
  for (const port of PORTS) {
    const open = await new Promise<boolean>((resolve) => {
      server.once('error', () => resolve(false));
      server.listen(port, '127.0.0.1', () => resolve(true));
    });
    server.removeAllListeners('error');
    if (open) return (server.address() as AddressInfo).port;
  }
  throw new Error('no free port');
}

/** Why this request gets nothing. 204 answers the question that browsers ask before the real one. */
function refuse(request: IncomingMessage, origin: string, host: string, ticket: string): number | null {
  const { headers, method, url } = request;
  // A page of another site, or one that gave its own name to this address.
  if (headers.host !== host || headers.origin !== origin) return 403;
  if (url !== PATH) return 404;
  if (method === 'OPTIONS') return 204;
  if (method !== 'GET') return 405;
  const [given, expected] = [headers.authorization ?? '', `Bearer ${ticket}`].map((text) => Buffer.from(text));
  return given!.length === expected!.length && timingSafeEqual(given!, expected!) ? null : 401;
}

function allow(response: ServerResponse, origin: string): void {
  response.setHeader('Access-Control-Allow-Origin', origin);
  response.setHeader('Access-Control-Allow-Methods', 'GET');
  response.setHeader('Access-Control-Allow-Headers', 'Authorization');
  response.setHeader('Access-Control-Expose-Headers', 'Content-Length, X-File-Name');
  response.setHeader('Access-Control-Allow-Private-Network', 'true');
  response.setHeader('Vary', 'Origin');
}
