// Plays a clip with its two sounds. A video element only plays the first audio track, the PC: the
// microphone, copied by the engine to a file of its own, plays next to it and is kept in step.

/** Past this, the ear hears two distinct sounds. */
const TOLERANCE = 0.015;
/** Past this, catching up would take too long: the microphone jumps. */
const JUMP = 0.2;
/** Change of speed that nobody hears, to catch up. */
const NUDGE = 0.02;
/** A picture must show within 100 ms: slower seeks stop at key frames during a drag. */
const SLOW_SEEK_MS = 60;
/** Refreshes of the screen watched after each new picture. */
const WATCHED = 4;
/**
 * On some PCs, a new picture of the video holds the whole window for a moment, handles included. They
 * then get this many times as long to themselves before the next picture.
 */
const REST = 4;
const LONGEST_REST_MS = 150;

export class Player {
  readonly #video: HTMLVideoElement;
  readonly #keyFrames: number[];
  #microphone: HTMLAudioElement | null = null;
  /** The last position asked for, while the video is still on its way to another. */
  #next: { time: number; exact: boolean } | null = null;
  #target = 0;
  #end = 0;
  #seekStart = 0;
  #slow = false;
  #dragging = false;
  /** How long a new picture held the window, in ms. */
  #hold = 0;
  #rest = 0;
  #frame = 0;
  onTime: (time: number) => void = () => {};
  onPlaying: (playing: boolean) => void = () => {};

  constructor(video: HTMLVideoElement, keyFrames: number[], time: number) {
    this.#video = video;
    this.#keyFrames = keyFrames;
    this.#target = time;
    video.addEventListener('seeked', this.#onSeeked);
    this.#seek(time);
  }

  get time(): number {
    return this.#target;
  }

  get playing(): boolean {
    return this.#frame !== 0;
  }

  setMicrophone(element: HTMLAudioElement | null): void {
    this.#microphone = element;
    if (element && this.playing) this.#startMicrophone();
  }

  /** `exact`: false while dragging, where the key frame before is enough. */
  seek(time: number, exact = true): void {
    this.pause();
    this.#target = time;
    this.onTime(time);
    this.#dragging = !exact;
    if (exact) this.#wake();
    if (this.#video.seeking || this.#rest !== 0) this.#next = { time, exact };
    else this.#seek(exact || !this.#slow ? time : this.#keyFrameBefore(time));
  }

  play(end: number): void {
    this.#end = end;
    this.#wake();
    this.#next = null;
    if (Math.abs(this.#video.currentTime - this.#target) > 0.001) this.#video.currentTime = this.#target;
    this.#video.play().then(
      () => this.#startMicrophone(),
      () => this.pause(),
    );
    this.#frame = requestAnimationFrame(this.#follow);
    this.onPlaying(true);
  }

  pause(): void {
    if (!this.playing) return;
    cancelAnimationFrame(this.#frame);
    this.#frame = 0;
    this.#video.pause();
    this.#microphone?.pause();
    this.onPlaying(false);
  }

  /** Gives the decoders and their memory back. */
  close(): void {
    this.pause();
    this.#wake();
    this.#video.removeEventListener('seeked', this.#onSeeked);
    for (const media of [this.#video, this.#microphone]) {
      media?.removeAttribute('src');
      media?.load();
    }
  }

  #seek(time: number): void {
    this.#seekStart = performance.now();
    // Rounding must not show the picture before.
    this.#video.currentTime = time + 0.0005;
  }

  #onSeeked = (): void => {
    if (this.playing) return;
    if (!this.#next || this.#next.exact) this.#slow = performance.now() - this.#seekStart > SLOW_SEEK_MS;
    if (!this.#dragging) return this.#goOn();
    this.#measureHold();
    const rest = Math.min(this.#hold * REST, LONGEST_REST_MS);
    if (rest < 1) this.#goOn();
    else this.#rest = window.setTimeout(() => ((this.#rest = 0), this.#goOn()), rest);
  };

  /** On to the last position asked for meanwhile. */
  #goOn(): void {
    const next = this.#next;
    this.#next = null;
    if (next) this.#seek(next.exact || !this.#slow ? next.time : this.#keyFrameBefore(next.time));
  }

  #wake(): void {
    clearTimeout(this.#rest);
    this.#rest = 0;
  }

  /** The longest wait between two refreshes around a new picture, past the usual one. */
  #measureHold(): void {
    let [before, shortest, longest, left] = [0, Infinity, 0, WATCHED];
    const look = (now: number): void => {
      if (before) [shortest, longest] = [Math.min(shortest, now - before), Math.max(longest, now - before)];
      before = now;
      if (left-- > 0) requestAnimationFrame(look);
      else this.#hold = longest - shortest;
    };
    requestAnimationFrame(look);
  }

  #keyFrameBefore(time: number): number {
    return this.#keyFrames.findLast((key) => key <= time) ?? time;
  }

  #startMicrophone(): void {
    const microphone = this.#microphone;
    if (!microphone || !this.playing) return;
    microphone.currentTime = this.#video.currentTime;
    microphone.playbackRate = 1;
    void microphone.play().catch(() => {});
  }

  #follow = (): void => {
    const time = this.#video.currentTime;
    this.#target = Math.min(time, this.#end);
    this.onTime(this.#target);
    if (time >= this.#end || this.#video.ended) {
      this.pause();
      return;
    }
    this.#keepInStep(time);
    this.#frame = requestAnimationFrame(this.#follow);
  };

  #keepInStep(time: number): void {
    const microphone = this.#microphone;
    if (!microphone || microphone.paused || microphone.seeking || this.#video.seeking) return;
    const late = time - microphone.currentTime;
    if (Math.abs(late) > JUMP) microphone.currentTime = time;
    const rate = Math.abs(late) > TOLERANCE ? 1 + Math.sign(late) * NUDGE : 1;
    if (microphone.playbackRate !== rate) microphone.playbackRate = rate;
  }
}
