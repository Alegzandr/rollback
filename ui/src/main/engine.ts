// The connection to the engine: one JSON message per line, through a local named pipe.

import { spawn } from 'node:child_process';
import { existsSync } from 'node:fs';
import net from 'node:net';
import path from 'node:path';
import type { Answer } from '../shared/types.ts';

const RETRY_MS = 100;

/** Same formula as `pipe_name` in services/src/lib.rs. */
function pipeName(): string {
  if (process.env.ROLLBACK_PIPE) return process.env.ROLLBACK_PIPE;
  const user = Buffer.from((process.env.USERNAME ?? '').toLowerCase()).toString('hex');
  return `\\\\.\\pipe\\rollback-${user}`;
}

/** The interface is in a folder of its own, next to the engine. */
function program(): string {
  return path.join(path.dirname(process.execPath), '..', 'Rollback.exe');
}

export class Engine {
  #socket: net.Socket | null = null;
  #connected = false;
  #waiting = new Map<number, (answer: Answer) => void>();
  #next = 0;
  #closed = false;
  /** The identifier of the engine, for Windows. */
  #process: number | null = null;
  #onEvent: (event: string, data: unknown) => void;

  constructor(onEvent: (event: string, data: unknown) => void) {
    this.#onEvent = onEvent;
    this.#connect();
  }

  get connected(): boolean {
    return this.#connected;
  }

  #connect(): void {
    if (this.#closed) return;
    const socket = net.connect(pipeName());
    socket.setEncoding('utf8');
    let rest = '';
    socket.on('connect', () => {
      this.#socket = socket;
      this.#connected = true;
      this.#onEvent('connected', true);
      void this.ask<{ process: number }>('hello').then((hello) => (this.#process = hello?.process ?? null));
    });
    socket.on('data', (text: string) => {
      const lines = (rest + text).split('\n');
      rest = lines.pop() ?? '';
      for (const line of lines) this.#read(line);
    });
    // "close" always follows.
    socket.on('error', () => {});
    socket.on('close', () => {
      const wasConnected = this.#connected;
      this.#socket = null;
      this.#connected = false;
      for (const answer of this.#waiting.values()) answer(disconnected);
      this.#waiting.clear();
      if (wasConnected) {
        this.#onEvent('connected', false);
        this.#explainEnd();
      }
      setTimeout(() => this.#connect(), RETRY_MS);
    });
  }

  /** Ended from the task manager, the engine could not say that it quits. After a crash, the window stays. */
  #explainEnd(): void {
    if (!this.#process || this.#closed || !existsSync(program())) return;
    const question = spawn(program(), ['--ended-by-hand', String(this.#process)], { stdio: 'ignore' });
    question.on('error', () => {});
    question.on('exit', (code) => {
      if (code === 0) this.#onEvent('quit', null);
    });
  }

  #read(line: string): void {
    const message = JSON.parse(line);
    if (message.event) {
      this.#onEvent(message.event, message.data);
      return;
    }
    this.#waiting.get(message.id)?.(message);
    this.#waiting.delete(message.id);
  }

  call(method: string, params?: unknown): Promise<Answer> {
    const socket = this.#socket;
    if (!socket) return Promise.resolve(disconnected);
    const id = ++this.#next;
    return new Promise((resolve) => {
      this.#waiting.set(id, resolve);
      socket.write(`${JSON.stringify({ id, method, params: params ?? null })}\n`);
    });
  }

  /** The result, or nothing when it failed. */
  async ask<T>(method: string, params?: unknown): Promise<T | null> {
    const answer = await this.call(method, params);
    return 'result' in answer ? (answer.result as T) : null;
  }

  /** The engine refuses to run twice by itself. */
  start(): void {
    if (this.#connected || !existsSync(program())) return;
    spawn(program(), ['--background'], { detached: true, stdio: 'ignore' }).unref();
  }

  /** Sends what is left, then lets go. */
  close(): Promise<void> {
    this.#closed = true;
    const socket = this.#socket;
    if (!socket) return Promise.resolve();
    return new Promise((resolve) => {
      socket.end(resolve);
      setTimeout(resolve, 300);
    });
  }
}

const disconnected: Answer = { error: { code: 'disconnected', message: 'The engine does not answer' } };
