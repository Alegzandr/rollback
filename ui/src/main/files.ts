// Serves the page, the clips and their previews to the window, under rollback://app/.
// The page never sees a path: it asks for a clip by its number.

import { protocol } from 'electron';
import { createReadStream } from 'node:fs';
import { open, readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import { Readable } from 'node:stream';
import type { Engine } from './engine.ts';

export const ORIGIN = 'rollback://app';

const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
  '.jpg': 'image/jpeg',
  '.bin': 'application/octet-stream',
  '.m4a': 'audio/mp4',
  '.mp4': 'video/mp4',
};

const POLICY = [
  "default-src 'none'",
  "script-src 'self'",
  "style-src 'self' 'unsafe-inline'",
  "font-src 'self'",
  "img-src 'self'",
  "media-src 'self'",
  "connect-src 'self'",
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'",
].join('; ');

const PREVIEWS = new Set(['thumbnail.jpg', 'poster.jpg', 'strip.jpg', 'waves.bin', 'microphone.m4a']);

/** Before the application is ready. */
export function declareScheme(): void {
  const privileges = { standard: true, secure: true, supportFetchAPI: true, stream: true, codeCache: true };
  protocol.registerSchemesAsPrivileged([{ scheme: 'rollback', privileges }]);
}

export function serveFiles(page: string, engine: Engine): void {
  let previews: Promise<string | null> | null = null;
  const previewsFolder = async (): Promise<string | null> => {
    previews ??= engine.ask<{ previews: string }>('hello').then((hello) => hello?.previews ?? null);
    const folder = await previews;
    if (!folder) previews = null;
    return folder;
  };

  protocol.handle('rollback', async (request) => {
    const url = new URL(request.url);
    const parts = url.pathname.split('/').slice(1);
    try {
      if (parts[0] === 'clip' && /^\d+$/.test(parts[1] ?? '')) {
        // Asked each time: the clip may have moved to another folder.
        const file = await engine.ask<string>('clip.path', { id: Number(parts[1]) });
        return file ? await sendPart(file, request) : missing();
      }
      if (parts[0] === 'preview' && /^\d+(-\d+)?$/.test(parts[1] ?? '') && PREVIEWS.has(parts[2] ?? '')) {
        const folder = await previewsFolder();
        // Another folder is used once the clip changes: these files never do.
        return folder ? await sendPart(path.join(folder, parts[1]!, parts[2]!), request, 'max-age=31536000, immutable') : missing();
      }
      const file = path.join(page, url.pathname === '/' ? 'index.html' : path.normalize(url.pathname));
      if (!file.startsWith(page + path.sep)) return missing();
      return new Response(await readFile(file), { headers: { ...type(file), 'Content-Security-Policy': POLICY } });
    } catch {
      return missing();
    }
  });
}

function type(file: string): { 'Content-Type': string } {
  return { 'Content-Type': TYPES[path.extname(file).toLowerCase()] ?? 'application/octet-stream' };
}

function missing(): Response {
  return new Response(null, { status: 404 });
}

/** Players read a video by parts, wherever they need. */
async function sendPart(file: string, request: Request, cache = 'no-store'): Promise<Response> {
  const { size } = await stat(file);
  const headers = { ...type(file), 'Accept-Ranges': 'bytes', 'Cache-Control': cache };
  const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.get('Range') ?? '');
  if (!range) {
    const body = Readable.toWeb(createReadStream(file)) as ReadableStream;
    return new Response(body, { headers: { ...headers, 'Content-Length': String(size) } });
  }
  const start = Number(range[1]);
  const end = Math.min(range[2] ? Number(range[2]) : size - 1, size - 1);
  if (start > end) return new Response(null, { status: 416, headers: { 'Content-Range': `bytes */${size}` } });
  // Opened here, so that a file that cannot be read gives an error and not an empty answer.
  const handle = await open(file);
  const stream = handle.createReadStream({ start, end, highWaterMark: 256 * 1024 });
  return new Response(Readable.toWeb(stream) as ReadableStream, {
    status: 206,
    headers: {
      ...headers,
      'Content-Length': String(end - start + 1),
      'Content-Range': `bytes ${start}-${end}/${size}`,
    },
  });
}
